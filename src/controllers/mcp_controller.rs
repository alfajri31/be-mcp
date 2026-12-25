use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::services::mcp_service;
use crate::services::project_session_service;

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, StatusCode, header::HeaderName},
    response::{IntoResponse, Response},
};

pub async fn handle_mcp(
    State(app_state): State<AppState>,
    Json(request): Json<McpRequest>,
) -> Response {

    println!("MCP REQUEST METHOD: {}", request.method);
    
    // Periksa apakah request adalah initialize
    let is_initialize = request.method == "initialize";

    // Proses request MCP
    let response = mcp_service::process_request(request, &app_state).await;

    let mut http_response = match response {
        Some(response) => (StatusCode::OK, Json(response)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    };

    // Buat session ketika initialize
    if is_initialize {
        let session_id =
            project_session_service::ProjectSessionStore::create_session(&app_state.pool)
                .await
                .expect("Failed to create MCP session");

        let header_name = HeaderName::from_static("mcp-session-id");
        let header_value = HeaderValue::from_str(&session_id).expect("Invalid MCP session ID");

        http_response
            .headers_mut()
            .insert(header_name, header_value);
    }

    http_response
}
