use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use laflix_core::LaflixError;
use serde_json::json;

/// Wrapper that turns any `LaflixError` into the API's standard JSON error body:
/// `{ "error": { "code": "...", "message": "...", "status": 404 } }`.
#[derive(Debug)]
pub struct ApiError(pub LaflixError);

impl From<LaflixError> for ApiError {
    fn from(value: LaflixError) -> Self {
        Self(value)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.0.status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = Json(json!({
            "error": {
                "code": self.0.code(),
                "message": self.0.to_string(),
                "status": status.as_u16(),
            }
        }));
        (status, body).into_response()
    }
}

pub type ApiResult<T> = std::result::Result<T, ApiError>;
