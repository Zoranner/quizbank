use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use uuid::Uuid;

use crate::domain::question::{Question, QuestionStatus};
use crate::state::AppState;
use crate::storage::questions::{
    QuestionListQuery as StorageQuestionListQuery, QuestionRepository, QuestionRepositoryError,
};

use super::dto::{
    ErrorResponse, PageResponse, QuestionListQuery, QuestionResponse, QuestionStatusDto,
};

pub fn router() -> Router {
    Router::new()
        .route("/", get(list_questions))
        .route("/{question_id}", get(get_question))
}

pub fn router_with_state(state: AppState) -> Router {
    Router::new()
        .route("/", get(list_questions_with_state))
        .route("/{question_id}", get(get_question_with_state))
        .with_state(state)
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

async fn list_questions_with_state(
    State(state): State<AppState>,
    Query(query): Query<QuestionListQuery>,
) -> Result<Json<PageResponse<QuestionResponse>>, ApiError> {
    let page = normalize_page(query.page);
    let page_size = normalize_page_size(query.page_size);
    let repository = QuestionRepository::new(state.pool);
    let storage_query = to_storage_query(query, page, page_size);
    let total = repository.count(storage_query.clone()).await?;
    let questions = repository.list(storage_query).await?;

    Ok(Json(PageResponse {
        total,
        items: questions.into_iter().map(Into::into).collect(),
        page,
        page_size,
    }))
}

async fn get_question_with_state(
    State(state): State<AppState>,
    Path(question_id): Path<String>,
) -> Result<Json<QuestionResponse>, ApiError> {
    let question_id = Uuid::parse_str(&question_id).map_err(|_| ApiError::QuestionNotFound)?;
    let repository = QuestionRepository::new(state.pool);
    let question = repository
        .find_by_id(question_id)
        .await?
        .ok_or(ApiError::QuestionNotFound)?;

    Ok(Json(question.into()))
}

fn normalize_page(page: Option<u32>) -> u32 {
    page.unwrap_or(1).max(1)
}

fn normalize_page_size(page_size: Option<u32>) -> u32 {
    page_size.unwrap_or(20).clamp(1, 100)
}

fn to_storage_query(
    query: QuestionListQuery,
    page: u32,
    page_size: u32,
) -> StorageQuestionListQuery {
    StorageQuestionListQuery {
        document_id: query.document_id,
        question_type: query.question_type,
        status: query.status.map(Into::into),
        page: i64::from(page),
        page_size: i64::from(page_size),
    }
}

impl From<Question> for QuestionResponse {
    fn from(question: Question) -> Self {
        Self {
            id: question.id.to_string(),
            document_id: question.document_id,
            chunk_id: question.chunk_id.to_string(),
            question_type: question.question_type,
            stem: question.stem,
            options: question.options,
            answer: question.answer,
            explanation: question.explanation,
            status: question.status.into(),
        }
    }
}

impl From<QuestionStatus> for QuestionStatusDto {
    fn from(status: QuestionStatus) -> Self {
        match status {
            QuestionStatus::Draft => Self::Draft,
            QuestionStatus::Ready => Self::Ready,
        }
    }
}

impl From<QuestionStatusDto> for QuestionStatus {
    fn from(status: QuestionStatusDto) -> Self {
        match status {
            QuestionStatusDto::Draft => Self::Draft,
            QuestionStatusDto::Ready => Self::Ready,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum ApiError {
    #[error("question not found")]
    QuestionNotFound,
    #[error(transparent)]
    Questions(#[from] QuestionRepositoryError),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let (status, code, message) = match self {
            Self::QuestionNotFound => (
                StatusCode::NOT_FOUND,
                "question_not_found",
                "question not found".to_owned(),
            ),
            other => {
                tracing::error!(error = %other, "question API internal error");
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
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use chrono::Utc;
    use serde_json::json;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::domain::question::{Question, QuestionStatus};
    use crate::worker::ProcessingQueue;

    use super::*;

    #[test]
    fn question_pagination_params_are_normalized_before_storage_query() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(3)), 3);

        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(1000)), 100);
    }

    #[test]
    fn api_question_query_maps_to_storage_query() {
        let query = QuestionListQuery {
            document_id: Some("doc-a".to_owned()),
            question_type: Some("single_choice".to_owned()),
            status: Some(QuestionStatusDto::Ready),
            page: Some(2),
            page_size: Some(50),
        };

        let storage_query = to_storage_query(query, 2, 50);

        assert_eq!(storage_query.document_id, Some("doc-a".to_owned()));
        assert_eq!(
            storage_query.question_type,
            Some("single_choice".to_owned())
        );
        assert_eq!(storage_query.status, Some(QuestionStatus::Ready));
        assert_eq!(storage_query.page, 2);
        assert_eq!(storage_query.page_size, 50);
    }

    #[test]
    fn question_response_uses_existing_dto_shape() {
        let id = Uuid::new_v4();
        let chunk_id = Uuid::new_v4();
        let question = Question {
            id,
            document_id: "doc-a".to_owned(),
            chunk_id,
            question_type: "single_choice".to_owned(),
            stem: "Which option is correct?".to_owned(),
            options: Some(json!(["A", "B"])),
            answer: json!("A"),
            explanation: "Because A matches the source.".to_owned(),
            status: QuestionStatus::Draft,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let response: QuestionResponse = question.into();

        assert_eq!(response.id, id.to_string());
        assert_eq!(response.document_id, "doc-a");
        assert_eq!(response.chunk_id, chunk_id.to_string());
        assert_eq!(response.question_type, "single_choice");
        assert_eq!(response.stem, "Which option is correct?");
        assert_eq!(response.options, Some(json!(["A", "B"])));
        assert_eq!(response.answer, json!("A"));
        assert_eq!(response.explanation, "Because A matches the source.");
        assert_eq!(response.status, QuestionStatusDto::Draft);
    }

    #[tokio::test]
    async fn stateful_question_detail_returns_404_for_unknown_id_shape() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://quizbank:quizbank@127.0.0.1:1/quizbank")
            .expect("lazy pool should build");
        let (queue, _receiver) = ProcessingQueue::new(1);
        let state = AppState::new(pool, std::env::temp_dir(), queue);

        let response = router_with_state(state)
            .oneshot(
                Request::builder()
                    .uri("/not-a-uuid")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body should be readable");
        let payload: serde_json::Value =
            serde_json::from_slice(&body).expect("body should be json");

        assert_eq!(payload["error"]["code"], "question_not_found");
        assert_eq!(payload["error"]["message"], "question not found");
    }
}
