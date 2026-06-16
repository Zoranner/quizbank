use super::parse::PipelineError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildChunksInput {
    pub document_id: String,
}

impl BuildChunksInput {
    pub fn new(document_id: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildChunksOutput {
    pub document_id: String,
}

pub async fn build_chunks(input: BuildChunksInput) -> Result<BuildChunksOutput, PipelineError> {
    Ok(BuildChunksOutput {
        document_id: input.document_id,
    })
}
