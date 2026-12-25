use crate::dto::request::mcp_request::McpRequest;
use crate::services::mcp_service;

use axum::{Json, http::StatusCode, response::IntoResponse};

pub async fn handle_mcp(Json(request): Json<McpRequest>) -> impl IntoResponse {
    let response = mcp_service::process_request(request).await;

    match response {
        Some(response) => (StatusCode::OK, Json(response)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
