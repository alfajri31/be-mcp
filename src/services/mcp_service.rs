use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::dto::response::mcp_response::{McpErrorResponse, McpResponse};
use crate::services::project_session_service::ProjectSessionStore;
use crate::services::{command_service, health_service, ssh_service};

use serde_json::{Value, json};

pub async fn process_request(
    request: McpRequest,
    app_state: &AppState,
    session_id: Option<&str>,
) -> Option<McpResponse> {
    let id = request.id?;

    let result = match request.method.as_str() {
        "initialize" => {
            let protocol_version = request
                .params
                .as_ref()
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str)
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
            "tools": build_tool_list(app_state)
        })),
        "tools/call" => {
            return handle_tool_call(id, request.params.as_ref(), app_state, session_id).await;
        }
        _ => {
            return Some(McpResponse {
                jsonrpc: "2.0".to_string(),
                id: Some(id),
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
        id: Some(id),
        result,
        error: None,
    })
}

fn build_tool_list(app_state: &AppState) -> Vec<Value> {
    let mut tools = vec![
        json!({
            "name": "ping",
            "description": "Check whether MiniAgent MCP server is working.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "health_check",
            "description": "Check MiniAgent server health status.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
    ];

    let mut project_names = app_state.project_registry.list();
    project_names.sort();

    for project_name in project_names {
        tools.extend([
            json!({
                "name": format!("{project_name}::execute_command"),
                "description": format!("Execute an allowlisted command in project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "command_text": {
                            "type": "string",
                            "description": "A single allowlisted command, for example pwd, ls, git status, cargo check, or cargo fmt."
                        }
                    },
                    "required": ["command_text"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": format!("{project_name}::read_structure"),
                "description": format!("Read directory and file structure of project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }),
            json!({
                "name": format!("{project_name}::read_file"),
                "description": format!("Read a file from project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "nama_file": {
                            "type": "string",
                            "description": "Relative file path from project root, for example src/main.rs."
                        }
                    },
                    "required": ["nama_file"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": format!("{project_name}::replace_file"),
                "description": format!("Replace the content of an existing file in project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "nama_file": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["nama_file", "content"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": format!("{project_name}::add_folder"),
                "description": format!("Create a folder and any missing parent folders in project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "nama_folder": {
                            "type": "string",
                            "description": "Project-relative folder path, including project name, for example be-mcp/src/new_module."
                        }
                    },
                    "required": ["nama_folder"],
                    "additionalProperties": false
                }
            }),
            json!({
                "name": format!("{project_name}::add_file"),
                "description": format!("Create a new file in project {project_name}."),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "nama_file": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["nama_file", "content"],
                    "additionalProperties": false
                }
            }),
        ]);
    }

    tools
}

async fn handle_tool_call(
    id: Value,
    params: Option<&Value>,
    app_state: &AppState,
    session_id: Option<&str>,
) -> Option<McpResponse> {
    let tool_name = params
        .and_then(|value| value.get("name"))
        .and_then(Value::as_str);

    let Some(tool_name) = tool_name else {
        return tool_error(id, "Missing required argument: name");
    };

    match tool_name {
        "ping" => tool_success(id, "pong"),
        "health_check" => {
            let output = health_service::execute().await;
            tool_success(id, &output)
        }
        _ => {
            let Some((project_name, action)) = tool_name.split_once("::") else {
                return tool_error(id, "Unknown tool");
            };

            let Some(project_config) = app_state.project_registry.get(project_name) else {
                return tool_error(id, &format!("Project '{project_name}' is not registered."));
            };

            let arguments = params.and_then(|value| value.get("arguments"));

            if action == "execute_command" {
                let Some(session_id) = session_id else {
                    return tool_error(id, "MCP session ID is required for execute_command");
                };

                let session_valid = match ProjectSessionStore::validate_session(
                    &app_state.pool,
                    session_id,
                )
                .await
                {
                    Ok(valid) => valid,
                    Err(error) => {
                        eprintln!("Failed to validate MCP session: {error}");
                        return tool_error(id, "Failed to validate MCP session");
                    }
                };

                if !session_valid {
                    return tool_error(id, "MCP session is invalid or expired");
                }

                let Some(command_text) = get_string_argument(arguments, "command_text") else {
                    return tool_error(id, "Missing required argument: command_text");
                };

                return match command_service::execute_command(
                    &app_state.pool,
                    project_config,
                    session_id,
                    project_name,
                    &command_text,
                )
                .await
                {
                    Ok(output) => tool_success(id, &output),
                    Err(error) => tool_error(id, &error),
                };
            }

            let project_config = project_config.clone();

            let task = match action {
                "read_structure" => tokio::task::spawn_blocking(move || {
                    ssh_service::read_project_structure(&project_config)
                }),
                "read_file" => {
                    let Some(file_path) = get_string_argument(arguments, "nama_file") else {
                        return tool_error(id, "Missing required argument: nama_file");
                    };
                    tokio::task::spawn_blocking(move || {
                        ssh_service::read_file(&project_config, &file_path)
                    })
                }
                "replace_file" => {
                    let Some(file_path) = get_string_argument(arguments, "nama_file") else {
                        return tool_error(id, "Missing required argument: nama_file");
                    };
                    let Some(file_content) = get_string_argument(arguments, "content") else {
                        return tool_error(id, "Missing required argument: content");
                    };
                    tokio::task::spawn_blocking(move || {
                        ssh_service::replace_file(&project_config, &file_path, &file_content)
                    })
                }
                "add_folder" => {
                    let Some(folder_path) = get_string_argument(arguments, "nama_folder") else {
                        return tool_error(id, "Missing required argument: nama_folder");
                    };
                    tokio::task::spawn_blocking(move || {
                        ssh_service::add_folder(&project_config, &folder_path)
                    })
                }
                "add_file" => {
                    let Some(file_path) = get_string_argument(arguments, "nama_file") else {
                        return tool_error(id, "Missing required argument: nama_file");
                    };
                    let Some(file_content) = get_string_argument(arguments, "content") else {
                        return tool_error(id, "Missing required argument: content");
                    };
                    tokio::task::spawn_blocking(move || {
                        ssh_service::add_file(&project_config, &file_path, &file_content)
                    })
                }
                _ => return tool_error(id, &format!("Unknown action: {action}")),
            };

            match task.await {
                Ok(Ok(output)) => tool_success(id, &output),
                Ok(Err(error)) => tool_error(id, &format!("SSH operation failed: {error}")),
                Err(error) => {
                    eprintln!("SSH blocking task failed: {error}");
                    tool_error(id, "SSH task execution failed.")
                }
            }
        }
    }
}

fn get_string_argument(arguments: Option<&Value>, name: &str) -> Option<String> {
    arguments?.get(name)?.as_str().map(str::to_owned)
}

fn tool_success(id: Value, message: &str) -> Option<McpResponse> {
    Some(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: Some(id),
        result: Some(json!({
            "content": [{
                "type": "text",
                "text": message
            }],
            "isError": false
        })),
        error: None,
    })
}

fn tool_error(id: Value, message: &str) -> Option<McpResponse> {
    Some(McpResponse {
        jsonrpc: "2.0".to_string(),
        id: Some(id),
        result: Some(json!({
            "content": [{
                "type": "text",
                "text": message
            }],
            "isError": true
        })),
        error: None,
    })
}
