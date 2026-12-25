use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::services::mcp_service;

use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};

pub async fn handle_mcp(
    State(app_state): State<AppState>,
    Json(request): Json<McpRequest>,
) -> impl IntoResponse {
    let response = mcp_service::process_request(request, &app_state).await;

    match response {
        Some(response) => (StatusCode::OK, Json(response)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
