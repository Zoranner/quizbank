use crate::storage::files::{FileStorageError, LocalFileStorage};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDocumentInput {
    pub document_id: String,
}

impl ParseDocumentInput {
    pub fn new(document_id: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDocumentOutput {
    pub document_id: String,
}

pub async fn parse_document_from_storage(
    storage: &LocalFileStorage,
    input: ParseDocumentInput,
) -> Result<ParseDocumentOutput, PipelineError> {
    let bytes = storage.read_origin_bytes(&input.document_id).await?;
    let markdown = String::from_utf8(bytes)?;
    let parsed_json = serde_json::json!({
        "document_id": input.document_id,
        "parser": "plain-text-placeholder"
    });
    let parsed_json = serde_json::to_vec(&parsed_json)?;

    storage
        .save_parsed_outputs(&input.document_id, &parsed_json, &markdown)
        .await?;

    Ok(ParseDocumentOutput {
        document_id: input.document_id,
    })
}

pub async fn parse_document(
    input: ParseDocumentInput,
) -> Result<ParseDocumentOutput, PipelineError> {
    Ok(ParseDocumentOutput {
        document_id: input.document_id,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PipelineError {
    #[error(transparent)]
    FileStorage(#[from] FileStorageError),
    #[error("origin file is not valid UTF-8: {0}")]
    InvalidUtf8(String),
    #[error("json error: {0}")]
    Json(String),
    #[error("llm error: {0}")]
    Llm(String),
}

impl From<std::string::FromUtf8Error> for PipelineError {
    fn from(error: std::string::FromUtf8Error) -> Self {
        Self::InvalidUtf8(error.to_string())
    }
}

impl From<serde_json::Error> for PipelineError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}
