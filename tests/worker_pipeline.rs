use quizbank::pipeline::{
    build_chunks, generate_questions, parse_document, BuildChunksInput, GenerateQuestionsInput,
    ParseDocumentInput,
};
use quizbank::worker::{
    recovery_action_for_status, retry_process, DocumentStatus, ProcessingJob, ProcessingQueue,
    ProcessingType, RecoveryAction, MAX_PROCESS_ATTEMPTS,
};

#[tokio::test]
async fn processing_queue_receives_enqueued_jobs_in_order() {
    let (queue, mut receiver) = ProcessingQueue::new(8);
    let parse_job = ProcessingJob::new("doc-a", ProcessingType::ParseDocument);
    let chunk_job = ProcessingJob::new("doc-b", ProcessingType::BuildChunks);

    queue
        .enqueue(parse_job.clone())
        .await
        .expect("enqueue parse");
    queue
        .enqueue(chunk_job.clone())
        .await
        .expect("enqueue chunk");

    assert_eq!(receiver.recv().await, Some(parse_job));
    assert_eq!(receiver.recv().await, Some(chunk_job));
}

#[tokio::test]
async fn retry_process_allows_three_total_attempts() {
    let mut attempts = 0;

    let result = retry_process(
        &ProcessingJob::new("doc-a", ProcessingType::ParseDocument),
        || {
            attempts += 1;
            async move {
                if attempts < MAX_PROCESS_ATTEMPTS {
                    Err("marker unavailable".to_owned())
                } else {
                    Ok("parsed")
                }
            }
        },
    )
    .await;

    assert_eq!(result, Ok("parsed"));
    assert_eq!(attempts, MAX_PROCESS_ATTEMPTS);
}

#[tokio::test]
async fn retry_process_stops_after_third_failure() {
    let mut attempts = 0;

    let result = retry_process(
        &ProcessingJob::new("doc-a", ProcessingType::GenerateQuestions),
        || {
            attempts += 1;
            async { Err::<(), _>("ollama timeout".to_owned()) }
        },
    )
    .await;

    assert_eq!(result, Err("ollama timeout".to_owned()));
    assert_eq!(attempts, MAX_PROCESS_ATTEMPTS);
}

#[test]
fn recovery_action_matches_document_status_rules() {
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Uploaded),
        RecoveryAction::Enqueue(ProcessingType::ParseDocument)
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Parsing),
        RecoveryAction::Enqueue(ProcessingType::ParseDocument)
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Parsed),
        RecoveryAction::Enqueue(ProcessingType::BuildChunks)
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Chunking),
        RecoveryAction::CleanChunksAndQuestionsThenEnqueue(ProcessingType::BuildChunks)
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Chunked),
        RecoveryAction::DoNotEnqueue
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Generating),
        RecoveryAction::DoNotEnqueue
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Generated),
        RecoveryAction::DoNotEnqueue
    );
    assert_eq!(
        recovery_action_for_status(DocumentStatus::Failed),
        RecoveryAction::DoNotEnqueue
    );
}

#[tokio::test]
async fn pipeline_placeholders_return_process_results() {
    let parsed = parse_document(ParseDocumentInput::new("doc-a")).await;
    let chunked = build_chunks(BuildChunksInput::new("doc-a")).await;
    let generated = generate_questions(GenerateQuestionsInput::new("doc-a")).await;

    assert_eq!(parsed.expect("parse result").document_id, "doc-a");
    assert_eq!(chunked.expect("chunk result").document_id, "doc-a");
    assert_eq!(generated.expect("generate result").document_id, "doc-a");
}
