use std::future::Future;
use std::sync::Arc;

use sqlx::PgPool;
use tokio::sync::{mpsc, Semaphore};

use crate::domain::document::DocumentStatus as DomainDocumentStatus;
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerLimits {
    pub parse_concurrency: usize,
    pub llm_concurrency: usize,
}

impl WorkerLimits {
    pub fn new(parse_concurrency: usize, llm_concurrency: usize) -> Self {
        Self {
            parse_concurrency: parse_concurrency.max(1),
            llm_concurrency: llm_concurrency.max(1),
        }
    }
}

#[derive(Clone)]
struct WorkerSemaphores {
    parse: Arc<Semaphore>,
    llm: Arc<Semaphore>,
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
    let semaphores = WorkerSemaphores {
        parse: Arc::new(Semaphore::new(limits.parse_concurrency)),
        llm: Arc::new(Semaphore::new(limits.llm_concurrency)),
    };

    spawn_job_dispatcher(receiver, move |job| {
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

fn spawn_job_dispatcher<Handler, Fut>(mut receiver: mpsc::Receiver<ProcessingJob>, handler: Handler)
where
    Handler: Fn(ProcessingJob) -> Fut + Clone + Send + 'static,
    Fut: Future<Output = Result<(), WorkerError>> + Send + 'static,
{
    tokio::spawn(async move {
        while let Some(job) = receiver.recv().await {
            let handler = handler.clone();
            tokio::spawn(async move {
                if let Err(error) = handler(job).await {
                    tracing::error!(error = %error, "background job failed");
                }
            });
        }
    });
}

async fn process_job(
    pool: PgPool,
    files: LocalFileStorage,
    marker: Option<MarkerClient>,
    llm: Option<OllamaClient>,
    semaphores: WorkerSemaphores,
    job: ProcessingJob,
) -> Result<(), WorkerError> {
    match job.process_type {
        ProcessingType::ParseDocument => {
            let _permit = semaphores
                .parse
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
                .await?;
            process_build_chunks(
                pool,
                files,
                ProcessingJob::new(job.document_id, ProcessingType::BuildChunks),
            )
            .await?;
        }
        ProcessingType::BuildChunks => {
            let _permit = semaphores
                .parse
                .acquire()
                .await
                .map_err(|_| WorkerError::SemaphoreClosed)?;
            process_build_chunks(pool, files, job).await?;
        }
        ProcessingType::GenerateQuestions => {
            let _permit = semaphores
                .llm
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
        .await?;
    QuestionRepository::new(pool.clone())
        .delete_by_document(&job.document_id)
        .await?;
    let chunks = ChunkRepository::new(pool.clone());
    chunks.delete_by_document(&job.document_id).await?;
    let output = retry_process(&job, || {
        build_chunks_from_storage(&files, BuildChunksInput::new(&job.document_id))
    })
    .await?;
    chunks
        .insert_many(&output.document_id, &output.chunks)
        .await?;
    documents
        .update_status(&job.document_id, DomainDocumentStatus::Chunked)
        .await?;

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
        .await?;
    let chunks = ChunkRepository::new(pool.clone())
        .list_by_document(&job.document_id)
        .await?;
    let repository = QuestionRepository::new(pool);
    let mut questions = Vec::new();
    for step in generate_questions_steps() {
        match step {
            GenerateQuestionsStep::DeleteExisting => {
                repository.delete_by_document(&job.document_id).await?;
            }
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
            GenerateQuestionsStep::InsertNew => {
                repository.insert_many(&questions).await?;
            }
        }
    }
    documents
        .update_status(&job.document_id, DomainDocumentStatus::Generated)
        .await?;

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
    DeleteExisting,
    BuildNew,
    InsertNew,
}

fn generate_questions_steps() -> [GenerateQuestionsStep; 3] {
    [
        GenerateQuestionsStep::DeleteExisting,
        GenerateQuestionsStep::BuildNew,
        GenerateQuestionsStep::InsertNew,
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
        DocumentStatus::Chunked | DocumentStatus::Generating | DocumentStatus::Generated => {
            RecoveryAction::DoNotEnqueue
        }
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

    #[test]
    fn generating_status_waits_for_user_to_trigger_generation_after_restart() {
        assert_eq!(
            recovery_action_for_status(DocumentStatus::Generating),
            RecoveryAction::DoNotEnqueue
        );
    }

    #[test]
    fn generate_questions_deletes_existing_questions_before_inserting_new_questions() {
        assert_eq!(
            generate_questions_steps(),
            [
                GenerateQuestionsStep::DeleteExisting,
                GenerateQuestionsStep::BuildNew,
                GenerateQuestionsStep::InsertNew
            ]
        );
    }
}
