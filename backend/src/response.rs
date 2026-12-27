// Unified success response envelope for the whole API

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiResponse<T> {
    #[schema(example = "success")]
    pub status: &'static str,
    #[schema(example = 200)]
    pub status_code: u16,
    #[schema(example = "Operation completed successfully")]
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmptyResponse {
    #[schema(example = "success")]
    pub status: &'static str,
    #[schema(example = 200)]
    pub status_code: u16,
    #[schema(example = "Operation completed successfully")]
    pub message: String,
    #[schema(value_type = Option<Object>, example = json!(null))]
    pub data: Option<()>,
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        let http_status = StatusCode::from_u16(self.status_code).unwrap_or(StatusCode::OK);
        (http_status, Json(self)).into_response()
    }
}

impl<T> ApiResponse<T> {
    /// Returns a `200 OK` `ApiResponse<T>` with a custom message and payload.
    pub fn ok(message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            status_code: StatusCode::OK.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }

    /// Returns a `201 Created` `ApiResponse<T>` with a custom message and payload.
    pub fn created(message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            status_code: StatusCode::CREATED.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }

    /// Returns an `ApiResponse<T>` with any custom HTTP status code and message.
    pub fn with_status(status: StatusCode, message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            status_code: status.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }
}

/// Helper for endpoints with no payload (e.g., `DELETE /orders/{id}`), returning `AppResult<ApiResponse<()>>`.
impl ApiResponse<()> {
    pub fn empty(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status: "success",
            status_code: status.as_u16(),
            message: message.into(),
            data: None,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use axum::body::to_bytes;
    use serde_json::Value;

    #[tokio::test]
    async fn api_response_ok_formats_envelope() {
        let response = ApiResponse::ok("Orders retrieved successfully", vec![1, 2]).into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["status"], "success");
        assert_eq!(body["status_code"], 200);
        assert_eq!(body["message"], "Orders retrieved successfully");
        assert_eq!(body["data"], serde_json::json!([1, 2]));
    }

    #[tokio::test]
    async fn api_response_created_sets_201() {
        let response = ApiResponse::created("Order created", "order_1").into_response();
        assert_eq!(response.status(), StatusCode::CREATED);

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["status"], "success");
        assert_eq!(body["status_code"], 201);
        assert_eq!(body["message"], "Order created");
        assert_eq!(body["data"], "order_1");
    }

    #[tokio::test]
    async fn api_response_empty_omits_data_field() {
        let response = ApiResponse::empty(StatusCode::OK, "Order deleted").into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["status"], "success");
        assert_eq!(body["status_code"], 200);
        assert_eq!(body["message"], "Order deleted");
        assert!(body.get("data").is_none());
    }
}
