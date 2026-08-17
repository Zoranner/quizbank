use axum::{
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};

use crate::domain::document::{Document, DocumentStatus, NewDocument};
use crate::state::AppState;
use crate::storage::chunks::{ChunkRepository, ChunkRepositoryError};
use crate::storage::documents::{
    DocumentListQuery as StorageDocumentListQuery, DocumentRepository, DocumentRepositoryError,
};
use crate::storage::files::{sha256_hex, FileStorageError};

use super::dto::{
    ChunkResponse, ChunkSourceResponse, DeleteDocumentResponse, DocumentListQuery,
    DocumentResponse, DocumentStatusDto, DocumentStatusResponse, ErrorResponse, PageResponse,
};

pub fn router() -> Router {
    Router::new()
        .route("/", post(upload_document).get(list_documents))
        .route("/{document_id}", get(get_document).delete(delete_document))
        .route("/{document_id}/chunks", get(list_document_chunks))
        .route("/{document_id}/parse", post(parse_document))
        .route("/{document_id}/generate", post(generate_questions))
}

pub fn router_with_state(state: AppState) -> Router {
    Router::new()
        .route(
            "/",
            post(upload_document_with_state).get(list_documents_with_state),
        )
        .route(
            "/{document_id}",
            get(get_document_with_state).delete(delete_document_with_state),
        )
        .route(
            "/{document_id}/chunks",
            get(list_document_chunks_with_state),
        )
        .route("/{document_id}/parse", post(parse_document_with_state))
        .route(
            "/{document_id}/generate",
            post(generate_questions_with_state),
        )
        .with_state(state)
}

async fn upload_document() -> (StatusCode, Json<DocumentResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(document_placeholder(
            String::new(),
            DocumentStatusDto::Uploaded,
        )),
    )
}

async fn upload_document_with_state(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<DocumentResponse>), ApiError> {
    let mut upload = None;

    while let Some(field) = multipart.next_field().await.map_err(ApiError::Multipart)? {
        if field.name() == Some("file") {
            let file_name = field
                .file_name()
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "upload.bin".to_owned());
            let bytes = field.bytes().await.map_err(ApiError::Multipart)?;
            upload = Some((file_name, bytes));
            break;
        }
    }

    let (file_name, bytes) = upload.ok_or(ApiError::MissingFile)?;
    let documents = DocumentRepository::new(state.pool.clone());
    let document_id = sha256_hex(&bytes);
    if let Some(document) = documents.find_by_id(&document_id).await? {
        return Ok((StatusCode::OK, Json(document.into())));
    }

    state
        .files
        .save_origin_bytes_with_id(&document_id, &bytes)
        .await?;
    let document = documents
        .insert(&NewDocument::uploaded(document_id, file_name))
        .await?;
    state
        .queue
        .enqueue(crate::worker::ProcessingJob::new(
            document.id.clone(),
            crate::worker::ProcessingType::ParseDocument,
        ))
        .await
        .map_err(|_| ApiError::QueueClosed)?;

    Ok((StatusCode::OK, Json(document.into())))
}

async fn list_documents(
    Query(query): Query<DocumentListQuery>,
) -> Json<PageResponse<DocumentResponse>> {
    let _ = query.status;
    Json(PageResponse::empty(query.page, query.page_size))
}

async fn list_documents_with_state(
    State(state): State<AppState>,
    Query(query): Query<DocumentListQuery>,
) -> Result<Json<PageResponse<DocumentResponse>>, ApiError> {
    let page = normalize_page(query.page);
    let page_size = normalize_page_size(query.page_size);
    let status = query.status;
    let repository = DocumentRepository::new(state.pool);
    let storage_query = StorageDocumentListQuery {
        status: status.map(Into::into),
        page: i64::from(page),
        page_size: i64::from(page_size),
    };
    let total = repository.count(storage_query.clone()).await?;
    let documents = repository.list(storage_query).await?;

    Ok(Json(PageResponse {
        total,
        items: documents.into_iter().map(Into::into).collect(),
        page,
        page_size,
    }))
}

async fn get_document(Path(document_id): Path<String>) -> (StatusCode, Json<DocumentResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(document_placeholder(
            document_id,
            DocumentStatusDto::Uploaded,
        )),
    )
}

async fn get_document_with_state(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<DocumentResponse>, ApiError> {
    let repository = DocumentRepository::new(state.pool);
    let document = repository
        .find_by_id(&document_id)
        .await?
        .ok_or(ApiError::DocumentNotFound)?;

    Ok(Json(document.into()))
}

async fn delete_document(
    Path(_document_id): Path<String>,
) -> (StatusCode, Json<DeleteDocumentResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(DeleteDocumentResponse { deleted: false }),
    )
}

async fn delete_document_with_state(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<DeleteDocumentResponse>, ApiError> {
    let repository = DocumentRepository::new(state.pool);
    let deleted = repository.delete(&document_id).await?;
    if deleted {
        state.files.delete_document_files(&document_id).await?;
    }

    Ok(Json(DeleteDocumentResponse { deleted }))
}

async fn list_document_chunks(
    Path(_document_id): Path<String>,
) -> Json<PageResponse<ChunkResponse>> {
    Json(PageResponse::empty(Some(1), Some(20)))
}

async fn list_document_chunks_with_state(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<PageResponse<ChunkResponse>>, ApiError> {
    let repository = ChunkRepository::new(state.pool);
    let chunks = repository.list_by_document(&document_id).await?;
    let total = chunks.len() as u64;
    let items = chunks
        .into_iter()
        .map(|chunk| ChunkResponse {
            id: chunk.id.to_string(),
            chunk_index: chunk.chunk_index,
            content: chunk.content,
            source: ChunkSourceResponse {
                section_path: chunk.source.section_path,
                pages: chunk.source.pages,
                blocks: chunk.source.blocks,
            },
        })
        .collect();

    Ok(Json(PageResponse {
        items,
        page: 1,
        page_size: total.try_into().unwrap_or(u32::MAX).max(20),
        total,
    }))
}

async fn parse_document(
    Path(document_id): Path<String>,
) -> (StatusCode, Json<DocumentStatusResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(DocumentStatusResponse {
            document_id,
            status: DocumentStatusDto::Parsing,
        }),
    )
}

async fn parse_document_with_state(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<DocumentStatusResponse>, ApiError> {
    let repository = DocumentRepository::new(state.pool);
    let document = repository
        .update_status(&document_id, DocumentStatus::Parsing)
        .await?
        .ok_or(ApiError::DocumentNotFound)?;
    state
        .queue
        .enqueue(crate::worker::ProcessingJob::new(
            document.id.clone(),
            crate::worker::ProcessingType::ParseDocument,
        ))
        .await
        .map_err(|_| ApiError::QueueClosed)?;

    Ok(Json(DocumentStatusResponse {
        document_id: document.id,
        status: DocumentStatusDto::Parsing,
    }))
}

async fn generate_questions(
    Path(document_id): Path<String>,
) -> (StatusCode, Json<DocumentStatusResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(DocumentStatusResponse {
            document_id,
            status: DocumentStatusDto::Generating,
        }),
    )
}

async fn generate_questions_with_state(
    State(state): State<AppState>,
    Path(document_id): Path<String>,
) -> Result<Json<DocumentStatusResponse>, ApiError> {
    let documents = DocumentRepository::new(state.pool.clone());
    documents
        .find_by_id(&document_id)
        .await?
        .ok_or(ApiError::DocumentNotFound)?;

    let chunks = ChunkRepository::new(state.pool.clone())
        .list_by_document(&document_id)
        .await?;
    if chunks.is_empty() {
        return Err(ApiError::DocumentNotChunked);
    }

    let document = documents
        .update_status(&document_id, DocumentStatus::Generating)
        .await?
        .ok_or(ApiError::DocumentNotFound)?;
    state
        .queue
        .enqueue(crate::worker::ProcessingJob::new(
            document.id.clone(),
            crate::worker::ProcessingType::GenerateQuestions,
        ))
        .await
        .map_err(|_| ApiError::QueueClosed)?;

    Ok(Json(DocumentStatusResponse {
        document_id: document.id,
        status: DocumentStatusDto::Generating,
    }))
}

fn document_placeholder(document_id: String, status: DocumentStatusDto) -> DocumentResponse {
    DocumentResponse {
        document_id,
        file_name: String::new(),
        status,
        created_at: None,
        updated_at: None,
    }
}

fn normalize_page(page: Option<u32>) -> u32 {
    page.unwrap_or(1).max(1)
}

fn normalize_page_size(page_size: Option<u32>) -> u32 {
    page_size.unwrap_or(20).clamp(1, 100)
}

impl From<Document> for DocumentResponse {
    fn from(document: Document) -> Self {
        Self {
            document_id: document.id,
            file_name: document.file_name,
            status: document.status.into(),
            created_at: Some(document.created_at.to_rfc3339()),
            updated_at: Some(document.updated_at.to_rfc3339()),
        }
    }
}

impl From<DocumentStatus> for DocumentStatusDto {
    fn from(status: DocumentStatus) -> Self {
        match status {
            DocumentStatus::Uploaded => Self::Uploaded,
            DocumentStatus::Parsing => Self::Parsing,
            DocumentStatus::Parsed => Self::Parsed,
            DocumentStatus::Chunking => Self::Chunking,
            DocumentStatus::Chunked => Self::Chunked,
            DocumentStatus::Generating => Self::Generating,
            DocumentStatus::Generated => Self::Generated,
            DocumentStatus::Failed => Self::Failed,
        }
    }
}

impl From<DocumentStatusDto> for DocumentStatus {
    fn from(status: DocumentStatusDto) -> Self {
        match status {
            DocumentStatusDto::Uploaded => Self::Uploaded,
            DocumentStatusDto::Parsing => Self::Parsing,
            DocumentStatusDto::Parsed => Self::Parsed,
            DocumentStatusDto::Chunking => Self::Chunking,
            DocumentStatusDto::Chunked => Self::Chunked,
            DocumentStatusDto::Generating => Self::Generating,
            DocumentStatusDto::Generated => Self::Generated,
            DocumentStatusDto::Failed => Self::Failed,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum ApiError {
    #[error("multipart error: {0}")]
    Multipart(axum::extract::multipart::MultipartError),
    #[error("missing multipart field: file")]
    MissingFile,
    #[error("document not found")]
    DocumentNotFound,
    #[error("document has no chunks")]
    DocumentNotChunked,
    #[error(transparent)]
    Documents(#[from] DocumentRepositoryError),
    #[error(transparent)]
    Chunks(#[from] ChunkRepositoryError),
    #[error(transparent)]
    Files(#[from] FileStorageError),
    #[error("processing queue is closed")]
    QueueClosed,
}

impl axum::response::IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let (status, code, message) = match self {
            Self::MissingFile => (
                StatusCode::BAD_REQUEST,
                "missing_file",
                "multipart field `file` is required".to_owned(),
            ),
            Self::DocumentNotFound => (
                StatusCode::NOT_FOUND,
                "document_not_found",
                "document not found".to_owned(),
            ),
            Self::DocumentNotChunked => (
                StatusCode::CONFLICT,
                "document_not_chunked",
                "document has no chunks".to_owned(),
            ),
            Self::QueueClosed => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "queue_closed",
                "processing queue is closed".to_owned(),
            ),
            other => {
                tracing::error!(error = %other, "document API internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "internal server error".to_owned(),
                )
            }
        };

        (status, Json(ErrorResponse::with_message(code, message))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_pagination_params_are_normalized_before_storage_query() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(2)), 2);

        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(1000)), 100);
    }

    #[test]
    fn document_status_failed_serializes_without_failure_detail() {
        let response = DocumentResponse {
            document_id: "doc-a".to_owned(),
            file_name: "a.pdf".to_owned(),
            status: DocumentStatusDto::Failed,
            created_at: None,
            updated_at: None,
        };

        let payload = serde_json::to_value(response).expect("document response json");

        assert_eq!(payload["status"], "failed");
        assert!(payload.get("error").is_none());
        assert!(payload.get("failure_reason").is_none());
    }
}
