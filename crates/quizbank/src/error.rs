use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Config(#[from] crate::config::ConfigError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(transparent)]
    Worker(#[from] quizbank::worker::WorkerError),
    #[error(transparent)]
    Llm(#[from] quizbank::llm::LlmError),
    #[error(transparent)]
    Marker(#[from] quizbank::parser::MarkerError),
    #[error(transparent)]
    LogAppender(#[from] tracing_appender::rolling::InitError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    error: ErrorPayload,
}

#[derive(Debug, Serialize)]
struct ErrorPayload {
    code: &'static str,
    message: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = StatusCode::INTERNAL_SERVER_ERROR;
        let body = ErrorBody {
            error: ErrorPayload {
                code: "internal_error",
                message: self.to_string(),
            },
        };

        (status, Json(body)).into_response()
    }
}
