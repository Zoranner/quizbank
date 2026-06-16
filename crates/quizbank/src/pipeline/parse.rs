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

pub async fn parse_document(
    input: ParseDocumentInput,
) -> Result<ParseDocumentOutput, PipelineError> {
    Ok(ParseDocumentOutput {
        document_id: input.document_id,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("pipeline step failed")]
pub struct PipelineError;
