use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::dto::response::mcp_response::{McpErrorResponse, McpResponse};
use crate::services::health_service;

use serde_json::json;

pub async fn process_request(request: McpRequest, app_state: &AppState) -> Option<McpResponse> {
    let id = request.id.clone();

    // Notification tidak perlu mengembalikan JSON-RPC response.
    if id.is_none() {
        return None;
    }

    let result = match request.method.as_str() {
        "initialize" => {
            let protocol_version = request
                .params
                .as_ref()
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");

            Some(json!({
                "protocolVersion": protocol_version,
                "capabilities": {
                    "tools": {
                        "listChanged": false
                    }
                },
                "serverInfo": {
                    "name": "MiniAgent",
                    "version": "1.0.0"
                }
            }))
        }
        "tools/list" => Some(json!({
            "tools": [
                {
                    "name": "ping",
                    "description": "Check whether MiniAgent MCP server is working.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                },
                {
                    "name": "health_check",
                    "description": "Check MiniAgent server health status.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                },
                {
                    "name": "select_project",
                    "description": "Select an active project for the current MCP session.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "project_name": {
                                "type": "string",
                                "description": "Name of the project to select."
                            }
                        },
                        "required": ["project_name"],
                        "additionalProperties": false
                    }
                }
            ]
        })),
        "tools/call" => {
            let params = request.params.as_ref();

            let tool_name = params.and_then(|p| p.get("name")).and_then(|v| v.as_str());

            match tool_name {
                Some("health_check") => {
                    let output = health_service::execute().await;

                    return Some(McpResponse {
                        jsonrpc: "2.0".to_string(),
                        id,
                        result: Some(json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": output
                                }
                            ],
                            "isError": false
                        })),
                        error: None,
                    });
                }

                Some("select_project") => {
                    let project_name = params
                        .and_then(|p| p.get("arguments"))
                        .and_then(|a| a.get("project_name"))
                        .and_then(|v| v.as_str());

                    let Some(project_name) = project_name else {
                        return Some(McpResponse {
                            jsonrpc: "2.0".to_string(),
                            id,
                            result: Some(json!({
                                "content": [{
                                    "type": "text",
                                    "text": "Missing required argument: project_name"
                                }],
                                "isError": true
                            })),
                            error: None,
                        });
                    };

                    Some(json!({
                        "content": [{
                            "type": "text",
                            "text": format!(
                                "Project '{}' received. Database integration pending.",
                                project_name
                            )
                        }],
                        "isError": false
                    }))
                }

                //condition else dari fungsi match
                _ => {
                    return Some(McpResponse {
                        jsonrpc: "2.0".to_string(),
                        id,
                        result: Some(json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": "Unknown tool"
                                }
                            ],
                            "isError": true
                        })),
                        error: None,
                    });
                }
            }
        }

        _ => {
            return Some(McpResponse {
                jsonrpc: "2.0".to_string(),
                id,
                result: None,
                error: Some(McpErrorResponse {
                    code: -32601,
                    message: "Method not found".to_string(),
                }),
            });
        }
    };

    Some(McpResponse {
        jsonrpc: "2.0".to_string(),
        id,
        result,
        error: None,
    })
}
