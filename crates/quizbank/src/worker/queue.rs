use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessingType {
    ParseDocument,
    BuildChunks,
    GenerateQuestions,
}

impl ProcessingType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ParseDocument => "parse_document",
            Self::BuildChunks => "build_chunks",
            Self::GenerateQuestions => "generate_questions",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessingJob {
    pub document_id: String,
    pub process_type: ProcessingType,
}

impl ProcessingJob {
    pub fn new(document_id: impl Into<String>, process_type: ProcessingType) -> Self {
        Self {
            document_id: document_id.into(),
            process_type,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessingQueue {
    sender: mpsc::Sender<ProcessingJob>,
}

impl ProcessingQueue {
    pub fn new(capacity: usize) -> (Self, mpsc::Receiver<ProcessingJob>) {
        let (sender, receiver) = mpsc::channel(capacity);
        (Self { sender }, receiver)
    }

    pub async fn enqueue(
        &self,
        job: ProcessingJob,
    ) -> Result<(), mpsc::error::SendError<ProcessingJob>> {
        self.sender.send(job).await
    }
}
