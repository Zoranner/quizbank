use super::parse::PipelineError;
use crate::domain::chunk::Chunk;
use crate::domain::question::{NewQuestion, QuestionStatus};
use crate::llm::{LlmError, OllamaClient};
use serde_json::json;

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

pub fn generate_questions_from_chunks(document_id: &str, chunks: &[Chunk]) -> Vec<NewQuestion> {
    chunks
        .iter()
        .filter(|chunk| chunk.document_id == document_id)
        .filter_map(|chunk| {
            let content = chunk.content.trim();

            if content.is_empty() {
                None
            } else {
                Some(NewQuestion {
                    chunk_id: chunk.id,
                    question_type: "short_answer".to_owned(),
                    stem: format!("请简要回答以下内容的核心知识点：{content}"),
                    options: None,
                    answer: json!({ "answer": content }),
                    explanation: format!("本题由来源片段 {} 生成，依据内容：{content}", chunk.id),
                    status: QuestionStatus::Ready,
                })
            }
        })
        .collect()
}

pub async fn generate_questions_for_chunks(
    document_id: &str,
    chunks: &[Chunk],
    llm: &OllamaClient,
) -> Result<Vec<NewQuestion>, PipelineError> {
    let mut questions = Vec::new();

    for chunk in chunks
        .iter()
        .filter(|chunk| chunk.document_id == document_id)
        .filter(|chunk| !chunk.content.trim().is_empty())
    {
        questions.extend(llm.generate_questions_for_chunk(chunk).await?);
    }

    Ok(questions)
}

impl From<LlmError> for PipelineError {
    fn from(error: LlmError) -> Self {
        Self::Llm(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::chunk::{Chunk, ChunkSource};
    use uuid::Uuid;

    #[test]
    fn generate_questions_from_chunks_returns_empty_for_empty_chunks() {
        let questions = generate_questions_from_chunks("document-a", &[]);

        assert!(questions.is_empty());
    }

    #[test]
    fn generate_questions_from_chunks_builds_ready_question_for_non_empty_chunk() {
        let chunk_id = Uuid::new_v4();
        let chunk = Chunk {
            id: chunk_id,
            document_id: "document-a".to_owned(),
            chunk_index: 0,
            content: "  Rust 所有权用于在编译期管理内存安全。  ".to_owned(),
            source: ChunkSource {
                section_path: vec!["Rust 基础".to_owned()],
                pages: vec![3],
                blocks: vec![7],
            },
        };
        let blank_chunk = Chunk {
            id: Uuid::new_v4(),
            document_id: "document-a".to_owned(),
            chunk_index: 1,
            content: "   ".to_owned(),
            source: ChunkSource {
                section_path: Vec::new(),
                pages: Vec::new(),
                blocks: Vec::new(),
            },
        };
        let other_document_chunk = Chunk {
            id: Uuid::new_v4(),
            document_id: "document-b".to_owned(),
            chunk_index: 0,
            content: "这段内容不属于目标文档。".to_owned(),
            source: ChunkSource {
                section_path: Vec::new(),
                pages: Vec::new(),
                blocks: Vec::new(),
            },
        };

        let questions = generate_questions_from_chunks(
            "document-a",
            &[chunk.clone(), blank_chunk, other_document_chunk],
        );

        assert_eq!(questions.len(), 1);
        let question = &questions[0];
        assert_eq!(question.chunk_id, chunk_id);
        assert_eq!(question.question_type, "short_answer");
        assert_eq!(question.options, None);
        assert_eq!(question.status, QuestionStatus::Ready);
        assert!(question
            .stem
            .contains("Rust 所有权用于在编译期管理内存安全。"));
        assert_eq!(
            question.answer,
            serde_json::json!({ "answer": "Rust 所有权用于在编译期管理内存安全。" })
        );
        assert!(question.explanation.contains(&chunk.id.to_string()));
        assert!(question
            .explanation
            .contains("Rust 所有权用于在编译期管理内存安全。"));
    }
}
