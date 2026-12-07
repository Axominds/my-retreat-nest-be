use std::any::Any;

use axum::{
    body::Body,
    http::{Response, StatusCode},
};
use uuid::Uuid;

use crate::utils::{
    middlewares::request_id::current_request_id, response::to_error_response_with_message,
};

pub fn handle_panic(err: Box<dyn Any + Send + 'static>) -> Response<Body> {
    let detail: &str = if let Some(value) = err.downcast_ref::<String>() {
        value
    } else if let Some(value) = err.downcast_ref::<&str>() {
        value
    } else {
        "unknown panic payload"
    };

    let reference = current_request_id().unwrap_or_else(|| Uuid::new_v4().to_string());
    tracing::error!(
        request_id = %reference,
        panic = %detail,
        "Unhandled panic"
    );

    to_error_response_with_message(
        &format!("An internal error occurred. Reference: {reference}."),
        StatusCode::INTERNAL_SERVER_ERROR,
    )
}
