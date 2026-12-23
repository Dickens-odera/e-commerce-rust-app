// One error type for the whole API

use axum::{
    extract::{rejection::JsonRejection, FromRequest, Request},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Serialize)]
pub enum AppError {
    BadRequest(String),
    ValidationError {
        message: String,
        details: Value,
    },
    Unauthorized,
    Forbidden,
    NotFound(&'static str),
    Conflict(String),
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

/// Custom JSON extractor that converts Axum's plain-text `JsonRejection`
/// into our unified `AppError` JSON envelope.
#[derive(Debug)]
pub struct AppJson<T>(pub T);

impl<S, T> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(AppJson(value)),
            Err(rejection) => Err(AppError::from(rejection)),
        }
    }
}

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        let message = match rejection {
            JsonRejection::JsonDataError(err) => {
                format!("Invalid JSON payload: {}", err.body_text())
            }
            JsonRejection::JsonSyntaxError(_) => {
                "Malformed JSON syntax in request body".to_string()
            }
            JsonRejection::MissingJsonContentType(_) => {
                "Expected `Content-Type: application/json` header".to_string()
            }
            JsonRejection::BytesRejection(_) => {
                "Failed to read request body".to_string()
            }
            _ => "Invalid JSON request".to_string(),
        };

        AppError::BadRequest(message)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (http_status, error_code, message, field_details) = match self {
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                "BAD_REQUEST",
                msg,
                Value::Null,
            ),
            AppError::ValidationError { message, details } => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                message,
                details,
            ),
            AppError::NotFound(resource) => (
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                format!("{resource} not found"),
                Value::Null,
            ),
            AppError::Conflict(msg) => (
                StatusCode::CONFLICT,
                "CONFLICT",
                msg,
                Value::Null,
            ),
            AppError::Forbidden => (
                StatusCode::FORBIDDEN,
                "FORBIDDEN",
                "You are not allowed".to_string(),
                Value::Null,
            ),
            AppError::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                "Please sign in".to_string(),
                Value::Null,
            ),
            AppError::Internal(msg) => {
                tracing::error!("internal server error: {msg}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_SERVER_ERROR",
                    "Something went wrong".to_string(),
                    Value::Null,
                )
            }
        };

        let mut details = json!({ "error_code": error_code });
        if !field_details.is_null() {
            details["fields"] = field_details;
        }

        let body = json!({
            "status": "error",
            "status_code": http_status.as_u16(),
            "message": message,
            "details": details
        });

        (http_status, Json(body)).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match &err {
            // Row not found
            sqlx::Error::RowNotFound => AppError::NotFound("Record"),

            // Breaking a database unique violation (409)
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                AppError::Conflict("Record already exists".to_string())
            }

            // Breaking a database check constraint (400)
            sqlx::Error::Database(db) if db.is_check_violation() => {
                AppError::BadRequest("Invalid input".to_string())
            }

            // Anything else is an internal server error
            _ => AppError::Internal(err.to_string()),
        }
    }
}

pub fn one_of(value: &str, allowed: &[&str], field: &str) -> AppResult<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        let key = field.trim().to_lowercase().replace(' ', "_");
        Err(AppError::ValidationError {
            message: "Validation failed".to_string(),
            details: json!({
                key: format!("{field} must be one of: {}", allowed.join(", "))
            }),
        })
    }
}

pub fn require(value: &str, field: &str) -> AppResult<()> {
    if value.trim().is_empty() {
        let key = field.to_lowercase();
        Err(AppError::ValidationError {
            message: "Validation failed".to_string(),
            details: json!({
                key: format!("{field} is required")
            }),
        })
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use axum::body::{to_bytes, Body};
    use serde::Deserialize;

    #[test]
    fn blank_text_rejected() {
        assert!(require(" ", "Name").is_err());
        assert!(require("Dickens", "Name").is_ok());
    }

    #[test]
    fn only_listed_values_pass() {
        assert!(one_of("John", &["John", "Edwin"], "Name").is_ok());
        assert!(one_of("Dickens", &["John", "Edwin"], "Name").is_err());
    }

    #[tokio::test]
    async fn error_response_matches_unified_envelope() {
        let response = AppError::NotFound("Order").into_response();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body_bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body_bytes).unwrap();

        assert_eq!(body["status"], "error");
        assert_eq!(body["status_code"], 404);
        assert_eq!(body["message"], "Order not found");
        assert_eq!(body["details"]["error_code"], "NOT_FOUND");
    }

    #[tokio::test]
    async fn malformed_json_returns_app_error_envelope() {
        #[derive(Debug, Deserialize)]
        struct DummyPayload {
            #[allow(dead_code)]
            item_id: i64,
        }

        let req = Request::builder()
            .method("POST")
            .header("content-type", "application/json")
            .body(Body::from("{ bad json }"))
            .unwrap();

        let result = AppJson::<DummyPayload>::from_request(req, &()).await;
        assert!(result.is_err());

        let response = result.unwrap_err().into_response();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body_bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body_bytes).unwrap();

        assert_eq!(body["status"], "error");
        assert_eq!(body["status_code"], 400);
        assert_eq!(body["message"], "Malformed JSON syntax in request body");
        assert_eq!(body["details"]["error_code"], "BAD_REQUEST");
    }
}
