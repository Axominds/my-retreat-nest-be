use axum::{
    Json,
    body::Body,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use uuid::Uuid;

use crate::utils::middlewares::request_id::current_request_id;

#[derive(Serialize, Clone)]
struct ResponseData<T: Serialize, M: Serialize> {
    data: T,
    message: String,
    meta: Option<M>,
}

#[derive(Clone)]
pub struct CustomResponse<T: Serialize, M: Serialize> {
    status_code: StatusCode,
    data: T,
    message: String,
    meta: Option<M>,
}

// ---------------- IntoResponse -------------------

impl<T: Serialize, M: Serialize> IntoResponse for CustomResponse<T, M> {
    fn into_response(self) -> Response<Body> {
        let response_data = ResponseData {
            data: self.data,
            message: self.message,
            meta: self.meta,
        };
        (self.status_code, Json(&response_data)).into_response()
    }
}

// ---------------- Builder methods ----------------

impl<T: Serialize + Clone, M: Serialize + Clone> CustomResponse<T, M> {
    pub fn builder(data: T) -> CustomResponse<T, M> {
        Self {
            status_code: StatusCode::OK,
            data,
            message: String::new(),
            meta: None,
        }
    }

    pub fn message(mut self, message: &str) -> Self {
        self.message = message.to_string();
        self
    }

    pub fn meta(mut self, meta: M) -> Self {
        self.meta = Some(meta);
        self
    }

    pub fn status_code(mut self, status_code: StatusCode) -> Self {
        self.status_code = status_code;
        self
    }

    pub fn build(&self) -> Response<Body> {
        let response = Self {
            status_code: self.status_code,
            data: self.data.clone(),
            message: self.message.clone(),
            meta: self.meta.clone(),
        };
        response.into_response()
    }
}

// ---------------- Error helpers ----------------

pub fn to_error_response<E: std::fmt::Display>(e: E, status: StatusCode) -> Response<Body> {
    if status.is_server_error() {
        let reference = current_request_id().unwrap_or_else(|| Uuid::new_v4().to_string());
        tracing::error!(
            request_id = %reference,
            status = status.as_u16(),
            error = %e,
            "Request failed"
        );
        return to_error_response_with_message(
            &format!("An internal error occurred. Reference: {reference}."),
            status,
        );
    }

    CustomResponse::<(), ()>::builder(())
        .message(&e.to_string())
        .status_code(status)
        .build()
}

pub fn to_error_response_with_message(message: &str, status: StatusCode) -> Response<Body> {
    CustomResponse::<(), ()>::builder(())
        .message(message)
        .status_code(status)
        .build()
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    async fn response_body(response: Response<Body>) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn server_errors_are_sanitized() {
        let response = to_error_response(
            "relation \"users\" does not exist",
            StatusCode::INTERNAL_SERVER_ERROR,
        );
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = response_body(response).await;
        assert!(!body.contains("relation"));
        assert!(!body.contains("users"));
        assert!(body.contains("An internal error occurred."));
        assert!(body.contains("Reference:"));
    }

    #[tokio::test]
    async fn client_errors_keep_their_message() {
        let response = to_error_response("Invalid input.", StatusCode::BAD_REQUEST);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let body = response_body(response).await;
        assert!(body.contains("Invalid input."));
    }
}
