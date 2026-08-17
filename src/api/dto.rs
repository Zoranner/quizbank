use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStatusDto {
    Uploaded,
    Parsing,
    Parsed,
    Chunking,
    Chunked,
    Generating,
    Generated,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionStatusDto {
    Draft,
    Ready,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentResponse {
    pub document_id: String,
    pub file_name: String,
    pub status: DocumentStatusDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocumentStatusResponse {
    pub document_id: String,
    pub status: DocumentStatusDto,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteDocumentResponse {
    pub deleted: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DocumentListQuery {
    pub status: Option<DocumentStatusDto>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChunkResponse {
    pub id: String,
    pub chunk_index: i32,
    pub content: String,
    pub source: ChunkSourceResponse,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChunkSourceResponse {
    pub section_path: Vec<String>,
    pub pages: Vec<i32>,
    pub blocks: Vec<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestionListQuery {
    pub document_id: Option<String>,
    pub question_type: Option<String>,
    pub status: Option<QuestionStatusDto>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuestionResponse {
    pub id: String,
    pub document_id: String,
    pub chunk_id: String,
    pub question_type: String,
    pub stem: String,
    pub options: Option<Value>,
    pub answer: Value,
    pub explanation: String,
    pub status: QuestionStatusDto,
}

#[derive(Debug, Clone, Serialize)]
pub struct PageResponse<T> {
    pub items: Vec<T>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

impl<T> PageResponse<T> {
    pub fn empty(page: Option<u32>, page_size: Option<u32>) -> Self {
        Self {
            items: Vec::new(),
            page: page.unwrap_or(1),
            page_size: page_size.unwrap_or(20),
            total: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorResponse {
    pub error: ErrorPayload,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub code: &'static str,
    pub message: String,
}

impl ErrorResponse {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self::with_message(code, message.to_owned())
    }

    pub fn with_message(code: &'static str, message: String) -> Self {
        Self {
            error: ErrorPayload { code, message },
        }
    }
}
