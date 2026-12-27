use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::services::mcp_service;
use crate::services::project_session_service::ProjectSessionStore;
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header::HeaderName},
    response::{IntoResponse, Response},
};

pub async fn handle_mcp(
    State(app_state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<McpRequest>,
) -> Response {
    let is_initialize = request.method == "initialize";

    let session_id = headers
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok());

    let response = mcp_service::process_request(request, &app_state, session_id).await;
    let should_create_session = is_initialize && response.is_some();

    let mut http_response = match response {
        Some(response) => (StatusCode::OK, Json(response)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    };

    if should_create_session {
        let session_id = match ProjectSessionStore::create_session(&app_state.pool).await {
            Ok(session_id) => session_id,
            Err(error) => {
                eprintln!("Failed to create MCP session: {error}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        let header_value = match HeaderValue::from_str(&session_id) {
            Ok(value) => value,
            Err(error) => {
                eprintln!("Generated invalid MCP session ID: {error}");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        };

        http_response
            .headers_mut()
            .insert(HeaderName::from_static("mcp-session-id"), header_value);
    }

    http_response
}
