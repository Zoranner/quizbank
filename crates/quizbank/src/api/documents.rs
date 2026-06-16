use axum::{
    extract::{Path, Query},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};

use super::dto::{
    ChunkResponse, DeleteDocumentResponse, DocumentListQuery, DocumentResponse, DocumentStatusDto,
    DocumentStatusResponse, PageResponse,
};

pub fn router() -> Router {
    Router::new()
        .route("/", post(upload_document).get(list_documents))
        .route("/{document_id}", get(get_document).delete(delete_document))
        .route("/{document_id}/chunks", get(list_document_chunks))
        .route("/{document_id}/parse", post(parse_document))
        .route("/{document_id}/generate", post(generate_questions))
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

async fn list_documents(
    Query(query): Query<DocumentListQuery>,
) -> Json<PageResponse<DocumentResponse>> {
    let _ = query.status;
    Json(PageResponse::empty(query.page, query.page_size))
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

async fn delete_document(
    Path(_document_id): Path<String>,
) -> (StatusCode, Json<DeleteDocumentResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(DeleteDocumentResponse { deleted: false }),
    )
}

async fn list_document_chunks(
    Path(_document_id): Path<String>,
) -> Json<PageResponse<ChunkResponse>> {
    Json(PageResponse::empty(Some(1), Some(20)))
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

fn document_placeholder(document_id: String, status: DocumentStatusDto) -> DocumentResponse {
    DocumentResponse {
        document_id,
        file_name: String::new(),
        status,
        created_at: None,
        updated_at: None,
    }
}
