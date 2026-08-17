use axum::{routing::get, Json, Router};
use serde::Serialize;

use quizbank::{api, state::AppState};

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
}

#[cfg(test)]
pub fn build_router() -> Router {
    Router::new()
        .route("/health", get(health))
        .nest("/api", api::router())
}

pub fn build_router_with_state(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .nest("/api", api::router_with_state(state))
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use serde_json::Value;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_returns_ok() {
        let response = build_router()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn api_routes_are_registered_without_task_routes() {
        let cases = [
            ("POST", "/api/documents", StatusCode::NOT_IMPLEMENTED),
            ("GET", "/api/documents", StatusCode::OK),
            ("GET", "/api/documents/example", StatusCode::NOT_IMPLEMENTED),
            (
                "DELETE",
                "/api/documents/example",
                StatusCode::NOT_IMPLEMENTED,
            ),
            ("GET", "/api/documents/example/chunks", StatusCode::OK),
            (
                "POST",
                "/api/documents/example/parse",
                StatusCode::NOT_IMPLEMENTED,
            ),
            (
                "POST",
                "/api/documents/example/generate",
                StatusCode::NOT_IMPLEMENTED,
            ),
            ("GET", "/api/questions", StatusCode::OK),
            ("GET", "/api/questions/example", StatusCode::NOT_IMPLEMENTED),
            ("GET", "/api/tasks/example", StatusCode::NOT_FOUND),
        ];

        for (method, uri, expected_status) in cases {
            let response = build_router()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(uri)
                        .body(Body::empty())
                        .expect("request should build"),
                )
                .await
                .expect("request should succeed");

            assert_eq!(
                response.status(),
                expected_status,
                "{method} {uri} should return {expected_status}"
            );
        }
    }

    #[tokio::test]
    async fn api_fallback_uses_error_response_shape() {
        let response = build_router()
            .oneshot(
                Request::builder()
                    .uri("/api/tasks/example")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body should be readable");
        let payload: Value = serde_json::from_slice(&body).expect("body should be json");

        assert_eq!(payload["error"]["code"], "not_found");
        assert_eq!(payload["error"]["message"], "route not found");
    }

    #[tokio::test]
    async fn document_upload_response_has_document_shape_without_extra_fields() {
        let response = build_router()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/documents")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body should be readable");
        let payload: Value = serde_json::from_slice(&body).expect("body should be json");

        assert!(payload.get("duplicated").is_none());
        assert!(payload.get("task_id").is_none());
        assert!(payload.get("document_id").is_some());
        assert!(payload.get("file_name").is_some());
        assert_eq!(payload["status"], "uploaded");
    }

    #[tokio::test]
    async fn document_detail_response_has_document_shape() {
        let response = build_router()
            .oneshot(
                Request::builder()
                    .uri("/api/documents/example")
                    .body(Body::empty())
                    .expect("request should build"),
            )
            .await
            .expect("request should succeed");

        assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);

        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body should be readable");
        let payload: Value = serde_json::from_slice(&body).expect("body should be json");

        assert_eq!(payload["document_id"], "example");
        assert!(payload.get("file_name").is_some());
        assert_eq!(payload["status"], "uploaded");
    }
}
