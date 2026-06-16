use std::future::Future;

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
pub enum RecoveryAction {
    Enqueue(ProcessingType),
    CleanChunksAndQuestionsThenEnqueue(ProcessingType),
    DoNotEnqueue,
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
