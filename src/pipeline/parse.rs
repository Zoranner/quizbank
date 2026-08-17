use crate::parser::{MarkerClient, MarkerError};
use crate::storage::files::{FileStorageError, LocalFileStorage};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDocumentInput {
    pub document_id: String,
    pub file_name: String,
}

impl ParseDocumentInput {
    pub fn new(document_id: impl Into<String>) -> Self {
        let document_id = document_id.into();
        Self {
            file_name: document_id.clone(),
            document_id,
        }
    }

    pub fn with_file_name(document_id: impl Into<String>, file_name: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
            file_name: file_name.into(),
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

pub async fn parse_document_with_marker(
    storage: &LocalFileStorage,
    marker: &MarkerClient,
    input: ParseDocumentInput,
) -> Result<ParseDocumentOutput, PipelineError> {
    let bytes = storage.read_origin_bytes(&input.document_id).await?;
    let output = marker.parse_bytes(&input.file_name, bytes).await?;
    storage
        .save_parsed_outputs(&input.document_id, &output.parsed_json, &output.markdown)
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
    #[error("marker error: {0}")]
    Marker(String),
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

impl From<MarkerError> for PipelineError {
    fn from(error: MarkerError) -> Self {
        Self::Marker(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_input_preserves_original_file_name_for_marker() {
        let input = ParseDocumentInput::with_file_name("doc-a", "材料.pdf");

        assert_eq!(input.document_id, "doc-a");
        assert_eq!(input.file_name, "材料.pdf");
    }

    #[test]
    fn parse_input_default_file_name_keeps_legacy_document_id_behavior() {
        let input = ParseDocumentInput::new("doc-a");

        assert_eq!(input.document_id, "doc-a");
        assert_eq!(input.file_name, "doc-a");
    }
}
