use axum::{
    extract::{Path, Query},
    http::StatusCode,
    routing::get,
    Json, Router,
};

use super::dto::{PageResponse, QuestionListQuery, QuestionResponse, QuestionStatusDto};

pub fn router() -> Router {
    Router::new()
        .route("/", get(list_questions))
        .route("/{question_id}", get(get_question))
}

async fn list_questions(
    Query(query): Query<QuestionListQuery>,
) -> Json<PageResponse<QuestionResponse>> {
    let _ = (query.document_id, query.question_type, query.status);
    Json(PageResponse::empty(query.page, query.page_size))
}

async fn get_question(Path(question_id): Path<String>) -> (StatusCode, Json<QuestionResponse>) {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(QuestionResponse {
            id: question_id,
            document_id: String::new(),
            chunk_id: String::new(),
            question_type: String::new(),
            stem: String::new(),
            options: None,
            answer: serde_json::Value::Null,
            explanation: String::new(),
            status: QuestionStatusDto::Draft,
        }),
    )
}
