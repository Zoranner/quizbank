use super::parse::PipelineError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateQuestionsInput {
    pub document_id: String,
}

impl GenerateQuestionsInput {
    pub fn new(document_id: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateQuestionsOutput {
    pub document_id: String,
}

pub async fn generate_questions(
    input: GenerateQuestionsInput,
) -> Result<GenerateQuestionsOutput, PipelineError> {
    Ok(GenerateQuestionsOutput {
        document_id: input.document_id,
    })
}
