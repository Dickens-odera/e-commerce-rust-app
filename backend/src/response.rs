// Unified success response envelope for the whole API

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ApiResponse<T: Serialize> {
    pub status: &'static str,
    pub code: u16,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

impl<T: Serialize> ApiResponse<T> {
    /// Returns a `200 OK` `ApiResponse` with a custom message and payload.
    pub fn ok(message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            code: StatusCode::OK.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }

    /// Returns a `201 Created` `ApiResponse` with a custom message and payload.
    pub fn created(message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            code: StatusCode::CREATED.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }

    /// Returns an `ApiResponse` with any custom HTTP status code and message.
    pub fn with_status(status: StatusCode, message: impl Into<String>, data: T) -> Self {
        Self {
            status: "success",
            code: status.as_u16(),
            message: message.into(),
            data: Some(data),
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        let http_status = StatusCode::from_u16(self.code).unwrap_or(StatusCode::OK);
        (http_status, Json(self)).into_response()
    }
}

/// Drop-in replacement for `axum::Json<T>` when you want default `200 OK`
/// and `"Request successful"` without specifying a custom message.
#[derive(Debug)]
pub struct ApiJson<T>(pub T);

impl<T: Serialize> IntoResponse for ApiJson<T> {
    fn into_response(self) -> Response {
        ApiResponse::ok("Request successful", self.0).into_response()
    }
}

/// For endpoints with no payload (e.g. `DELETE /orders/{id}`), omitting `data`.
#[derive(Debug)]
pub struct ApiMessage(pub StatusCode, pub &'static str);

impl IntoResponse for ApiMessage {
    fn into_response(self) -> Response {
        ApiResponse::<()> {
            status: "success",
            code: self.0.as_u16(),
            message: self.1.to_string(),
            data: None,
        }
        .into_response()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use axum::body::to_bytes;
    use serde_json::Value;

    #[tokio::test]
    async fn api_response_ok_sets_custom_message() {
        let response = ApiResponse::ok("Orders retrieved successfully", vec![1, 2]).into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["status"], "success");
        assert_eq!(body["code"], 200);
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
        assert_eq!(body["code"], 201);
        assert_eq!(body["message"], "Order created");
        assert_eq!(body["data"], "order_1");
    }

    #[tokio::test]
    async fn api_message_omits_data_field() {
        let response = ApiMessage(StatusCode::OK, "Order deleted").into_response();
        assert_eq!(response.status(), StatusCode::OK);

        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();

        assert_eq!(body["status"], "success");
        assert_eq!(body["code"], 200);
        assert_eq!(body["message"], "Order deleted");
        assert!(body.get("data").is_none());
    }
}
