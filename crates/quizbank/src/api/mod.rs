use axum::{http::StatusCode, Json, Router};

pub mod documents;
pub mod dto;
pub mod questions;

use dto::ErrorResponse;

pub fn router() -> Router {
    Router::new()
        .nest("/documents", documents::router())
        .nest("/questions", questions::router())
        .fallback(not_found)
}

async fn not_found() -> (StatusCode, Json<ErrorResponse>) {
    (
        StatusCode::NOT_FOUND,
        Json(ErrorResponse::new("not_found", "route not found")),
    )
}
