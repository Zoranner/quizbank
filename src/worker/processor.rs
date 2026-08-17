use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex};

use sqlx::PgPool;
use tokio::sync::{mpsc, Notify, Semaphore};

use crate::domain::chunk::NewChunk;
use crate::domain::document::DocumentStatus as DomainDocumentStatus;
use crate::domain::question::NewQuestion;
use crate::llm::OllamaClient;
use crate::parser::MarkerClient;
use crate::pipeline::chunk::{build_chunks_from_storage, BuildChunksInput};
use crate::pipeline::generate::{generate_questions_for_chunks, generate_questions_from_chunks};
use crate::pipeline::parse::{
    parse_document_from_storage, parse_document_with_marker, ParseDocumentInput,
};
use crate::storage::chunks::ChunkRepository;
use crate::storage::documents::DocumentRepository;
use crate::storage::files::LocalFileStorage;
use crate::storage::questions::QuestionRepository;

use super::queue::{ProcessingJob, ProcessingType};
use super::MAX_PROCESS_ATTEMPTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentStatus {
    Uploaded,
    Parsing,
    Parsed,
    Chunking,
    Chunked,
    Generating,
    Generated,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerLimits {
    pub document_concurrency: usize,
    pub preprocessing_concurrency: usize,
    pub generation_concurrency: usize,
}

impl WorkerLimits {
    pub fn new(
        document_concurrency: usize,
        preprocessing_concurrency: usize,
        generation_concurrency: usize,
    ) -> Self {
        Self {
            document_concurrency,
            preprocessing_concurrency,
            generation_concurrency,
        }
    }
}

#[derive(Clone)]
struct WorkerSemaphores {
    document: Arc<Semaphore>,
    preprocessing: Arc<Semaphore>,
    generation: Arc<Semaphore>,
}

impl WorkerSemaphores {
    fn new(limits: WorkerLimits) -> Self {
        Self {
            document: Arc::new(Semaphore::new(limits.document_concurrency)),
            preprocessing: Arc::new(Semaphore::new(limits.preprocessing_concurrency)),
            generation: Arc::new(Semaphore::new(limits.generation_concurrency)),
        }
    }
}

#[derive(Clone, Default)]
struct DocumentLocks {
    active_documents: Arc<Mutex<HashSet<String>>>,
    released: Arc<Notify>,
}

pub async fn recover_startup_queue(
    pool: PgPool,
    queue: &crate::worker::ProcessingQueue,
) -> Result<(), WorkerError> {
    let documents = DocumentRepository::new(pool.clone())
        .documents_for_startup_recovery_decision()
        .await?;

    for document in documents {
        match recovery_action_for_status(document.status.into()) {
            RecoveryAction::Enqueue(process_type) => {
                queue
                    .enqueue(ProcessingJob::new(document.id, process_type))
                    .await?;
            }
            RecoveryAction::CleanChunksAndQuestionsThenEnqueue(process_type) => {
                QuestionRepository::new(pool.clone())
                    .delete_by_document(&document.id)
                    .await?;
                ChunkRepository::new(pool.clone())
                    .delete_by_document(&document.id)
                    .await?;
                queue
                    .enqueue(ProcessingJob::new(document.id, process_type))
                    .await?;
            }
            RecoveryAction::DoNotEnqueue => {}
        }
    }

    Ok(())
}

pub fn spawn_worker(
    pool: PgPool,
    files: LocalFileStorage,
    marker: Option<MarkerClient>,
    llm: Option<OllamaClient>,
    limits: WorkerLimits,
    receiver: mpsc::Receiver<ProcessingJob>,
) {
    let semaphores = WorkerSemaphores::new(limits);

    spawn_job_dispatcher_with_failure_status(pool.clone(), receiver, move |job| {
        process_job(
            pool.clone(),
            files.clone(),
            marker.clone(),
            llm.clone(),
            semaphores.clone(),
            job,
        )
    });
}

#[cfg(test)]
fn spawn_job_dispatcher<Handler, Fut>(mut receiver: mpsc::Receiver<ProcessingJob>, handler: Handler)
where
    Handler: Fn(ProcessingJob) -> Fut + Clone + Send + 'static,
    Fut: Future<Output = Result<(), WorkerError>> + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(job) = receiver.recv().await {
            let handler = handler.clone();
            tokio::spawn(async move {
                let document_id = job.document_id.clone();
                if let Err(error) = handler(job).await {
                    if let Some(status) = status_after_job_error(&error) {
                        tracing::error!(
                            document_id = %document_id,
                            status = status.as_str(),
                            error = %error,
                            "background job failed"
                        );
                    } else {
                        tracing::error!(document_id = %document_id, error = %error, "background job failed");
                    }
                }
            });
        }
    });
}

fn spawn_job_dispatcher_with_failure_status<Handler, Fut>(
    pool: PgPool,
    mut receiver: mpsc::Receiver<ProcessingJob>,
    handler: Handler,
) where
    Handler: Fn(ProcessingJob) -> Fut + Clone + Send + 'static,
    Fut: Future<Output = Result<(), WorkerError>> + Send + 'static,
{
    let document_locks = DocumentLocks::default();
    tokio::spawn(async move {
        while let Some(job) = receiver.recv().await {
            let handler = handler.clone();
            let pool = pool.clone();
            let document_locks = document_locks.clone();
            tokio::spawn(async move {
                let document_id = job.document_id.clone();
                let _document_guard = document_locks.acquire(&document_id).await;
                if let Err(error) = handler(job).await {
                    let failed_status = status_after_job_error(&error);
                    if let Some(status) = failed_status {
                        if let Err(status_error) = mark_document_failed(pool, &document_id).await {
                            tracing::error!(
                                document_id = %document_id,
                                error = %status_error,
                                "failed to mark document as failed"
                            );
                        }
                        tracing::error!(
                            document_id = %document_id,
                            status = status.as_str(),
                            error = %error,
                            "background job failed"
                        );
                    } else {
                        tracing::error!(document_id = %document_id, error = %error, "background job failed");
                    }
                }
            });
        }
    });
}

struct DocumentLockGuard {
    document_id: String,
    locks: DocumentLocks,
}

impl DocumentLocks {
    async fn acquire(&self, document_id: &str) -> DocumentLockGuard {
        loop {
            if let Some(guard) = self.try_acquire(document_id) {
                return guard;
            }

            self.released.notified().await;
        }
    }

    fn try_acquire(&self, document_id: &str) -> Option<DocumentLockGuard> {
        let mut active_documents = self
            .active_documents
            .lock()
            .expect("document locks should not be poisoned");
        if !active_documents.insert(document_id.to_owned()) {
            return None;
        }

        Some(DocumentLockGuard {
            document_id: document_id.to_owned(),
            locks: self.clone(),
        })
    }
}

impl Drop for DocumentLockGuard {
    fn drop(&mut self) {
        self.locks
            .active_documents
            .lock()
            .expect("document locks should not be poisoned")
            .remove(&self.document_id);
        self.locks.released.notify_waiters();
    }
}

async fn mark_document_failed(pool: PgPool, document_id: &str) -> Result<(), WorkerError> {
    let updated = DocumentRepository::new(pool)
        .update_status(document_id, DomainDocumentStatus::Failed)
        .await?;
    if updated.is_none() {
        return Err(WorkerError::DocumentNotFound(document_id.to_owned()));
    }

    Ok(())
}

fn status_after_job_error(error: &WorkerError) -> Option<DomainDocumentStatus> {
    match error {
        WorkerError::DocumentNotFound(_) => None,
        WorkerError::QueueClosed | WorkerError::SemaphoreClosed => None,
        WorkerError::Documents(_)
        | WorkerError::Chunks(_)
        | WorkerError::Questions(_)
        | WorkerError::Pipeline(_)
        | WorkerError::Sqlx(_)
        | WorkerError::Json(_) => Some(DomainDocumentStatus::Failed),
    }
}

async fn process_job(
    pool: PgPool,
    files: LocalFileStorage,
    marker: Option<MarkerClient>,
    llm: Option<OllamaClient>,
    semaphores: WorkerSemaphores,
    job: ProcessingJob,
) -> Result<(), WorkerError> {
    let _document_permit = semaphores
        .document
        .acquire()
        .await
        .map_err(|_| WorkerError::SemaphoreClosed)?;

    match job.process_type {
        ProcessingType::ParseDocument => {
            let _permit = semaphores
                .preprocessing
                .acquire()
                .await
                .map_err(|_| WorkerError::SemaphoreClosed)?;
            let repository = DocumentRepository::new(pool.clone());
            let document = repository
                .update_status(&job.document_id, DomainDocumentStatus::Parsing)
                .await?
                .ok_or_else(|| WorkerError::DocumentNotFound(job.document_id.clone()))?;
            if let Some(marker) = marker {
                retry_process(&job, || {
                    parse_document_with_marker(
                        &files,
                        &marker,
                        ParseDocumentInput::with_file_name(
                            &job.document_id,
                            document.file_name.clone(),
                        ),
                    )
                })
                .await?;
            } else {
                retry_process(&job, || {
                    parse_document_from_storage(&files, ParseDocumentInput::new(&job.document_id))
                })
                .await?;
            }
            repository
                .update_status(&job.document_id, DomainDocumentStatus::Parsed)
                .await?
                .ok_or_else(|| WorkerError::DocumentNotFound(job.document_id.clone()))?;
            process_build_chunks(
                pool,
                files,
                ProcessingJob::new(job.document_id, ProcessingType::BuildChunks),
            )
            .await?;
        }
        ProcessingType::BuildChunks => {
            let _permit = semaphores
                .preprocessing
                .acquire()
                .await
                .map_err(|_| WorkerError::SemaphoreClosed)?;
            process_build_chunks(pool, files, job).await?;
        }
        ProcessingType::GenerateQuestions => {
            let _permit = semaphores
                .generation
                .acquire()
                .await
                .map_err(|_| WorkerError::SemaphoreClosed)?;
            process_generate_questions(pool, llm, job).await?;
        }
    }

    Ok(())
}

async fn process_build_chunks(
    pool: PgPool,
    files: LocalFileStorage,
    job: ProcessingJob,
) -> Result<(), WorkerError> {
    let documents = DocumentRepository::new(pool.clone());
    documents
        .update_status(&job.document_id, DomainDocumentStatus::Chunking)
        .await?
        .ok_or_else(|| WorkerError::DocumentNotFound(job.document_id.clone()))?;
    let output = retry_process(&job, || {
        build_chunks_from_storage(&files, BuildChunksInput::new(&job.document_id))
    })
    .await?;
    replace_chunks_and_mark_chunked(pool, &output.document_id, &output.chunks).await?;

    Ok(())
}

async fn process_generate_questions(
    pool: PgPool,
    llm: Option<OllamaClient>,
    job: ProcessingJob,
) -> Result<(), WorkerError> {
    let documents = DocumentRepository::new(pool.clone());
    documents
        .update_status(&job.document_id, DomainDocumentStatus::Generating)
        .await?
        .ok_or_else(|| WorkerError::DocumentNotFound(job.document_id.clone()))?;
    let chunks = ChunkRepository::new(pool.clone())
        .list_by_document(&job.document_id)
        .await?;
    let mut questions = Vec::new();
    for step in generate_questions_steps() {
        match step {
            GenerateQuestionsStep::BuildNew => {
                questions = if let Some(llm) = llm.as_ref() {
                    retry_process(&job, || {
                        generate_questions_for_chunks(&job.document_id, &chunks, llm)
                    })
                    .await?
                } else {
                    retry_process(&job, || async {
                        Ok::<_, WorkerError>(generate_questions_from_chunks(
                            &job.document_id,
                            &chunks,
                        ))
                    })
                    .await?
                };
            }
            GenerateQuestionsStep::ReplaceExisting => {
                replace_questions_and_mark_generated(pool.clone(), &job.document_id, &questions)
                    .await?;
            }
        }
    }

    Ok(())
}

async fn replace_chunks_and_mark_chunked(
    pool: PgPool,
    document_id: &str,
    chunks: &[NewChunk],
) -> Result<(), WorkerError> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        DELETE FROM questions
        USING chunks
        WHERE questions.chunk_id = chunks.id
          AND chunks.document_id = $1
        "#,
    )
    .bind(document_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM chunks WHERE document_id = $1")
        .bind(document_id)
        .execute(&mut *tx)
        .await?;

    for chunk in chunks {
        let source_json = serde_json::to_value(&chunk.source)?;
        sqlx::query(
            r#"
            INSERT INTO chunks (document_id, chunk_index, content, source_json)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(document_id)
        .bind(chunk.chunk_index)
        .bind(&chunk.content)
        .bind(source_json)
        .execute(&mut *tx)
        .await?;
    }

    let rows_affected = sqlx::query(
        r#"
        UPDATE documents
        SET status = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(document_id)
    .bind(DomainDocumentStatus::Chunked.as_str())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if rows_affected == 0 {
        return Err(WorkerError::DocumentNotFound(document_id.to_owned()));
    }

    tx.commit().await?;
    Ok(())
}

async fn replace_questions_and_mark_generated(
    pool: PgPool,
    document_id: &str,
    questions: &[NewQuestion],
) -> Result<(), WorkerError> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        DELETE FROM questions
        USING chunks
        WHERE questions.chunk_id = chunks.id
          AND chunks.document_id = $1
        "#,
    )
    .bind(document_id)
    .execute(&mut *tx)
    .await?;

    for question in questions {
        sqlx::query(
            r#"
            INSERT INTO questions (
              chunk_id,
              question_type,
              stem,
              options_json,
              answer_json,
              explanation,
              status
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
        )
        .bind(question.chunk_id)
        .bind(&question.question_type)
        .bind(&question.stem)
        .bind(&question.options)
        .bind(&question.answer)
        .bind(&question.explanation)
        .bind(question.status.as_str())
        .execute(&mut *tx)
        .await?;
    }

    let rows_affected = sqlx::query(
        r#"
        UPDATE documents
        SET status = $2, updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(document_id)
    .bind(DomainDocumentStatus::Generated.as_str())
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if rows_affected == 0 {
        return Err(WorkerError::DocumentNotFound(document_id.to_owned()));
    }

    tx.commit().await?;
    Ok(())
}

impl From<DomainDocumentStatus> for DocumentStatus {
    fn from(status: DomainDocumentStatus) -> Self {
        match status {
            DomainDocumentStatus::Uploaded => Self::Uploaded,
            DomainDocumentStatus::Parsing => Self::Parsing,
            DomainDocumentStatus::Parsed => Self::Parsed,
            DomainDocumentStatus::Chunking => Self::Chunking,
            DomainDocumentStatus::Chunked => Self::Chunked,
            DomainDocumentStatus::Generating => Self::Generating,
            DomainDocumentStatus::Generated => Self::Generated,
            DomainDocumentStatus::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error(transparent)]
    Documents(#[from] crate::storage::documents::DocumentRepositoryError),
    #[error(transparent)]
    Chunks(#[from] crate::storage::chunks::ChunkRepositoryError),
    #[error(transparent)]
    Questions(#[from] crate::storage::questions::QuestionRepositoryError),
    #[error(transparent)]
    Pipeline(#[from] crate::pipeline::parse::PipelineError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("processing queue is closed")]
    QueueClosed,
    #[error("worker semaphore is closed")]
    SemaphoreClosed,
    #[error("document not found: {0}")]
    DocumentNotFound(String),
}

impl From<mpsc::error::SendError<ProcessingJob>> for WorkerError {
    fn from(_: mpsc::error::SendError<ProcessingJob>) -> Self {
        Self::QueueClosed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    Enqueue(ProcessingType),
    CleanChunksAndQuestionsThenEnqueue(ProcessingType),
    DoNotEnqueue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GenerateQuestionsStep {
    BuildNew,
    ReplaceExisting,
}

fn generate_questions_steps() -> [GenerateQuestionsStep; 2] {
    [
        GenerateQuestionsStep::BuildNew,
        GenerateQuestionsStep::ReplaceExisting,
    ]
}

pub fn recovery_action_for_status(status: DocumentStatus) -> RecoveryAction {
    match status {
        DocumentStatus::Uploaded | DocumentStatus::Parsing => {
            RecoveryAction::Enqueue(ProcessingType::ParseDocument)
        }
        DocumentStatus::Parsed => RecoveryAction::Enqueue(ProcessingType::BuildChunks),
        DocumentStatus::Chunking => {
            RecoveryAction::CleanChunksAndQuestionsThenEnqueue(ProcessingType::BuildChunks)
        }
        DocumentStatus::Chunked
        | DocumentStatus::Generating
        | DocumentStatus::Generated
        | DocumentStatus::Failed => RecoveryAction::DoNotEnqueue,
    }
}

pub async fn retry_process<T, E, Operation, Fut>(
    job: &ProcessingJob,
    mut operation: Operation,
) -> Result<T, E>
where
    E: std::fmt::Display,
    Operation: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    for attempt in 1..=MAX_PROCESS_ATTEMPTS {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(error) if attempt == MAX_PROCESS_ATTEMPTS => {
                tracing::error!(
                    document_id = %job.document_id,
                    process_type = job.process_type.as_str(),
                    attempt,
                    error_summary = %error,
                    "background process failed after maximum attempts"
                );
                return Err(error);
            }
            Err(error) => {
                tracing::warn!(
                    document_id = %job.document_id,
                    process_type = job.process_type.as_str(),
                    attempt,
                    error_summary = %error,
                    "background process attempt failed"
                );
            }
        }
    }

    unreachable!("retry loop always returns within MAX_PROCESS_ATTEMPTS");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use std::time::Duration;
    use tokio::sync::Notify;
    use tokio::time::timeout;

    #[tokio::test]
    async fn job_dispatcher_starts_next_job_while_previous_is_running() {
        let (queue, receiver) = crate::worker::ProcessingQueue::new(8);
        let started_jobs = Arc::new(AtomicUsize::new(0));
        let first_job_can_finish = Arc::new(Notify::new());
        let first_job_started = Arc::new(Notify::new());
        let second_job_started = Arc::new(Notify::new());

        spawn_job_dispatcher(receiver, {
            let started_jobs = Arc::clone(&started_jobs);
            let first_job_can_finish = Arc::clone(&first_job_can_finish);
            let first_job_started = Arc::clone(&first_job_started);
            let second_job_started = Arc::clone(&second_job_started);

            move |job| {
                let started_jobs = Arc::clone(&started_jobs);
                let first_job_can_finish = Arc::clone(&first_job_can_finish);
                let first_job_started = Arc::clone(&first_job_started);
                let second_job_started = Arc::clone(&second_job_started);

                async move {
                    started_jobs.fetch_add(1, Ordering::SeqCst);
                    if job.document_id == "doc-a" {
                        first_job_started.notify_one();
                        first_job_can_finish.notified().await;
                    } else {
                        second_job_started.notify_one();
                    }

                    Ok(())
                }
            }
        });

        queue
            .enqueue(ProcessingJob::new("doc-a", ProcessingType::ParseDocument))
            .await
            .expect("enqueue first job");
        timeout(Duration::from_millis(250), first_job_started.notified())
            .await
            .expect("first job should start");

        queue
            .enqueue(ProcessingJob::new("doc-b", ProcessingType::ParseDocument))
            .await
            .expect("enqueue second job");

        timeout(Duration::from_millis(250), second_job_started.notified())
            .await
            .expect("second job should start before first job finishes");

        first_job_can_finish.notify_one();
    }

    #[tokio::test]
    async fn document_concurrency_blocks_the_second_processing_job() {
        let limits = WorkerLimits::new(1, 2, 1);
        let semaphores = WorkerSemaphores::new(limits);
        let first_started = Arc::new(Notify::new());
        let first_can_finish = Arc::new(Notify::new());
        let second_started = Arc::new(Notify::new());

        let first = tokio::spawn({
            let semaphores = semaphores.clone();
            let first_started = Arc::clone(&first_started);
            let first_can_finish = Arc::clone(&first_can_finish);
            async move {
                let _permit = semaphores
                    .document
                    .acquire()
                    .await
                    .expect("document semaphore should remain open");
                first_started.notify_one();
                first_can_finish.notified().await;
            }
        });
        timeout(Duration::from_millis(250), first_started.notified())
            .await
            .expect("first job should start");

        let second = tokio::spawn({
            let semaphores = semaphores.clone();
            let second_started = Arc::clone(&second_started);
            async move {
                let _permit = semaphores
                    .document
                    .acquire()
                    .await
                    .expect("document semaphore should remain open");
                second_started.notify_one();
            }
        });
        timeout(Duration::from_millis(50), second_started.notified())
            .await
            .expect_err("second job must wait for the document concurrency permit");

        first_can_finish.notify_one();
        first.await.expect("first job should finish");
        timeout(Duration::from_millis(250), second_started.notified())
            .await
            .expect("second job should start after permit release");
        second.await.expect("second job should finish");
    }

    #[test]
    fn generating_status_waits_for_user_to_trigger_generation_after_restart() {
        assert_eq!(
            recovery_action_for_status(DocumentStatus::Generating),
            RecoveryAction::DoNotEnqueue
        );
    }

    #[test]
    fn failed_status_is_terminal_after_restart() {
        assert_eq!(
            recovery_action_for_status(DocumentStatus::Failed),
            RecoveryAction::DoNotEnqueue
        );
    }

    #[test]
    fn processing_errors_mark_document_failed() {
        let error = WorkerError::Pipeline(crate::pipeline::parse::PipelineError::Marker(
            "marker unavailable".to_owned(),
        ));

        assert_eq!(
            status_after_job_error(&error),
            Some(DomainDocumentStatus::Failed)
        );
    }

    #[test]
    fn missing_document_does_not_mark_document_failed() {
        let error = WorkerError::DocumentNotFound("missing-doc".to_owned());

        assert_eq!(status_after_job_error(&error), None);
    }

    #[test]
    fn document_locks_allow_only_one_active_guard_per_document() {
        let locks = DocumentLocks::default();
        let first_guard = locks.try_acquire("doc-a");
        let second_guard = locks.try_acquire("doc-a");

        assert!(first_guard.is_some());
        assert!(second_guard.is_none());
    }

    #[test]
    fn document_locks_release_when_guard_drops() {
        let locks = DocumentLocks::default();
        let first_guard = locks.try_acquire("doc-a");
        assert!(first_guard.is_some());

        drop(first_guard);

        assert!(locks.try_acquire("doc-a").is_some());
    }

    #[tokio::test]
    async fn document_locks_wait_until_active_guard_is_released() {
        let locks = DocumentLocks::default();
        let first_guard = locks.try_acquire("doc-a").expect("first guard");
        let waiter_locks = locks.clone();
        let waiter = tokio::spawn(async move { waiter_locks.acquire("doc-a").await });

        timeout(Duration::from_millis(50), async {
            while !waiter.is_finished() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect_err("waiter should still be blocked");

        drop(first_guard);

        timeout(Duration::from_millis(250), waiter)
            .await
            .expect("waiter should acquire after release")
            .expect("waiter task should finish");
    }

    #[test]
    fn generate_questions_replaces_existing_questions_after_building_new_questions() {
        assert_eq!(
            generate_questions_steps(),
            [
                GenerateQuestionsStep::BuildNew,
                GenerateQuestionsStep::ReplaceExisting
            ]
        );
    }
}
