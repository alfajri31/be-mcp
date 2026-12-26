use crate::app_state::AppState;
use crate::dto::request::mcp_request::McpRequest;
use crate::dto::response::mcp_response::{McpErrorResponse, McpResponse};
use crate::services::health_service;
use crate::services::project_session_service;
use crate::services::ssh_service;

use serde_json::json;

pub async fn process_request(
    request: McpRequest,
    app_state: &AppState,
    session_id: Option<&str>,
) -> Option<McpResponse> {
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
        "tools/list" => {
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

            // Ambil semua project dari ProjectRegistry.
            for project_name in app_state.project_registry.list() {
                // Tool untuk membaca struktur project.
                tools.push(json!({
                    "name": format!("{}::read_structure", project_name),
                    "description": format!(
                        "Read directory and file structure of project {}.",
                        project_name
                    ),
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                }));

                // Tool untuk membaca file project.
                tools.push(json!({
                    "name": format!("{}::read_file", project_name),
                    "description": format!(
                        "Read a file from project {}.",
                        project_name
                    ),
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
                }));

                // Tool untuk mengganti isi file project.
                tools.push(json!({
                    "name": format!("{}::replace_file", project_name),
                    "description": format!(
                        "Replace the content of an existing file in project {}.",
                        project_name
                    ),
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "nama_file": {
                                "type": "string",
                                "description": "Relative file path from project root, for example src/main.rs."
                            },
                            "content": {
                                "type": "string",
                                "description": "The complete new content of the file."
                            }
                        },
                        "required": ["nama_file", "content"],
                        "additionalProperties": false
                    }
                }));

                // Tool untuk membuat file baru.
                tools.push(json!({
                    "name": format!("{}::add_file", project_name),
                    "description": format!(
                        "Create a new file in project {}.",
                        project_name
                    ),
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "nama_file": {
                                "type": "string",
                                "description": "Relative file path from project root."
                            },
                            "content": {
                                "type": "string",
                                "description": "Initial content of the new file."
                            }
                        },
                        "required": ["nama_file", "content"],
                        "additionalProperties": false
                    }
                }));
            }

            Some(json!({
                "tools": tools
            }))
        }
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

                Some(name) if name.contains("::") => {
                    // Handler project dinamis yang baru
                    let Some((project_name, action)) = name.split_once("::") else {
                        return Some(McpResponse {
                            jsonrpc: "2.0".to_string(),
                            id,
                            result: Some(json!({
                                "content": [{
                                    "type": "text",
                                    "text": "Invalid tool name format."
                                }],
                                "isError": true
                            })),
                            error: None,
                        });
                    };

                    let Some(project_config) = app_state.project_registry.get(project_name) else {
                        return Some(McpResponse {
                            jsonrpc: "2.0".to_string(),
                            id,
                            result: Some(json!({
                                "content": [{
                                    "type": "text",
                                    "text": format!("Project '{}' is not registered.", project_name)
                                }],
                                "isError": true
                            })),
                            error: None,
                        });
                    };

                    let project_config = project_config.clone();

                    let result = match action {
                        "read_structure" => {
                            tokio::task::spawn_blocking(move || {
                                ssh_service::read_project_structure(&project_config)
                            })
                            .await
                        }

                        "read_file" => {
                            let file_path = params
                                .and_then(|p| p.get("arguments"))
                                .and_then(|a| a.get("nama_file"))
                                .and_then(|v| v.as_str());

                            let Some(file_path) = file_path else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required argument: nama_file"
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let file_path = file_path.to_string();

                            tokio::task::spawn_blocking(move || {
                                ssh_service::read_file(&project_config, &file_path)
                            })
                            .await
                        }

                        "replace_file" => {
                            let arguments = params.and_then(|p| p.get("arguments"));

                            let Some(arguments) = arguments else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required arguments."
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let file_path = arguments.get("nama_file").and_then(|v| v.as_str());

                            let Some(file_path) = file_path else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required argument: nama_file"
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let content = arguments.get("content").and_then(|v| v.as_str());

                            let Some(content) = content else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required argument: content"
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let file_path = file_path.to_string();
                            let content = content.to_string();

                            tokio::task::spawn_blocking(move || {
                                ssh_service::replace_file(&project_config, &file_path, &content)
                            })
                            .await
                        }

                        "add_file" => {
                            let arguments = params.and_then(|p| p.get("arguments"));

                            let Some(arguments) = arguments else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required arguments."
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let file_path = arguments.get("nama_file").and_then(|v| v.as_str());

                            let Some(file_path) = file_path else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required argument: nama_file"
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let content = arguments.get("content").and_then(|v| v.as_str());

                            let Some(content) = content else {
                                return Some(McpResponse {
                                    jsonrpc: "2.0".to_string(),
                                    id,
                                    result: Some(json!({
                                        "content": [{
                                            "type": "text",
                                            "text": "Missing required argument: content"
                                        }],
                                        "isError": true
                                    })),
                                    error: None,
                                });
                            };

                            let file_path = file_path.to_string();
                            let content = content.to_string();

                            tokio::task::spawn_blocking(move || {
                                ssh_service::add_file(&project_config, &file_path, &content)
                            })
                            .await
                        }

                        _ => {
                            return Some(McpResponse {
                                jsonrpc: "2.0".to_string(),
                                id,
                                result: Some(json!({
                                    "content": [{
                                        "type": "text",
                                        "text": format!("Unknown action: {}", action)
                                    }],
                                    "isError": true
                                })),
                                error: None,
                            });
                        }
                    };

                    match result {
                        Ok(Ok(output)) => Some(json!({
                            "content": [{
                                "type": "text",
                                "text": output
                            }],
                            "isError": false
                        })),

                        Ok(Err(error)) => Some(json!({
                            "content": [{
                                "type": "text",
                                "text": format!("SSH operation failed: {}", error)
                            }],
                            "isError": true
                        })),

                        Err(error) => {
                            eprintln!("SSH task failed: {}", error);

                            Some(json!({
                                "content": [{
                                    "type": "text",
                                    "text": "SSH task execution failed."
                                }],
                                "isError": true
                            }))
                        }
                    }
                }

                //dinonaktifkan sementara
                // Some("read_project_structure") => {
                //     let Some(session_id) = session_id else {
                //         return Some(McpResponse {
                //             jsonrpc: "2.0".to_string(),
                //             id,
                //             result: Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "MCP session ID is required."
                //                 }],
                //                 "isError": true
                //             })),
                //             error: None,
                //         });
                //     };

                //     let project_name = project_session_service::ProjectSessionStore::get_project(
                //         &app_state.pool,
                //         session_id,
                //     )
                //     .await;

                //     match project_name {
                //         // DATABASE QUERY BERHASIL DAN project_name DITEMUKAN.
                //         Ok(Some(project_name)) => {
                //             match app_state.project_registry.get(&project_name) {
                //                 // Project ditemukan di ProjectRegistry.
                //                 // Konfigurasi SSH tersedia dan project siap digunakan.
                //                 Some(project_config) => {
                //                     // Clone konfigurasi agar bisa dipindahkan ke blocking task.
                //                     let project_config = project_config.clone();

                //                     // SSH adalah operasi blocking, jalankan di thread khusus.
                //                     let result = tokio::task::spawn_blocking(move || {
                //                         ssh_service::read_project_structure(&project_config)
                //                     })
                //                     .await;

                //                     match result {
                //                         // SSH berhasil dan struktur project berhasil dibaca.
                //                         Ok(Ok(structure)) => Some(json!({
                //                             "content": [{
                //                                 "type": "text",
                //                                 "text": structure
                //                             }],
                //                             "isError": false
                //                         })),

                //                         // SSH gagal, misalnya authentication atau command gagal.
                //                         Ok(Err(error)) => {
                //                             eprintln!(
                //                                 "Failed to read project structure: {}",
                //                                 error
                //                             );

                //                             Some(json!({
                //                                 "content": [{
                //                                     "type": "text",
                //                                     "text": format!(
                //                                         "Failed to read project structure: {}",
                //                                         error
                //                                     )
                //                                 }],
                //                                 "isError": true
                //                             }))
                //                         }

                //                         // Blocking task gagal dijalankan atau mengalami panic.
                //                         Err(error) => {
                //                             eprintln!("SSH task failed: {}", error);

                //                             Some(json!({
                //                                 "content": [{
                //                                     "type": "text",
                //                                     "text": "SSH task execution failed."
                //                                 }],
                //                                 "isError": true
                //                             }))
                //                         }
                //                     }
                //                 }

                //                 // project_name ditemukan di database,
                //                 // tetapi tidak ditemukan di konfigurasi ProjectRegistry.
                //                 // Kemungkinan konfigurasi ENV project belum tersedia
                //                 // atau nama project tidak cocok.
                //                 None => Some(json!({
                //                     "content": [{
                //                         "type": "text",
                //                         "text": format!(
                //                             "Project '{}' is not registered in ProjectRegistry.",
                //                             project_name
                //                         )
                //                     }],
                //                     "isError": true
                //                 })),
                //             }
                //         }

                //         // QUERY BERHASIL, TETAPI project_name bernilai NULL.
                //         // Artinya session belum memiliki project aktif.
                //         // User perlu menjalankan tool project_registry terlebih dahulu.
                //         Ok(None) => Some(json!({
                //             "content": [{
                //                 "type": "text",
                //                 "text": "No project registered for this session. Please register a project first."
                //             }],
                //             "isError": true
                //         })),

                //         // QUERY DATABASE GAGAL.
                //         // Kemungkinan koneksi database bermasalah,
                //         // tabel tidak tersedia, atau terjadi SQL error.
                //         Err(error) => {
                //             eprintln!("Failed to get active project: {}", error);

                //             Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "Failed to retrieve active project from database."
                //                 }],
                //                 "isError": true
                //             }))
                //         }
                //     }
                // }

                // Some("read_file") => {
                //     // Pastikan MCP session tersedia.
                //     let Some(session_id) = session_id else {
                //         return Some(McpResponse {
                //             jsonrpc: "2.0".to_string(),
                //             id,
                //             result: Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "MCP session ID is required."
                //                 }],
                //                 "isError": true
                //             })),
                //             error: None,
                //         });
                //     };

                //     // Ambil nama file dari argument client.
                //     let file_path = params
                //         .and_then(|p| p.get("arguments"))
                //         .and_then(|a| a.get("nama_file"))
                //         .and_then(|v| v.as_str());

                //     let Some(file_path) = file_path else {
                //         return Some(McpResponse {
                //             jsonrpc: "2.0".to_string(),
                //             id,
                //             result: Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "Missing required argument: nama_file"
                //                 }],
                //                 "isError": true
                //             })),
                //             error: None,
                //         });
                //     };

                //     // Ambil project aktif dari database.
                //     let project_name = project_session_service::ProjectSessionStore::get_project(
                //         &app_state.pool,
                //         session_id,
                //     )
                //     .await;

                //     match project_name {
                //         Ok(Some(project_name)) => {
                //             // Cari konfigurasi SSH project.
                //             match app_state.project_registry.get(&project_name) {
                //                 Some(project_config) => {
                //                     let project_config = project_config.clone();
                //                     let file_path = file_path.to_string();

                //                     // Jalankan operasi SSH di blocking thread.
                //                     let result = tokio::task::spawn_blocking(move || {
                //                         ssh_service::read_file(&project_config, &file_path)
                //                     })
                //                     .await;

                //                     match result {
                //                         Ok(Ok(content)) => Some(json!({
                //                             "content": [{
                //                                 "type": "text",
                //                                 "text": content
                //                             }],
                //                             "isError": false
                //                         })),

                //                         Ok(Err(error)) => Some(json!({
                //                             "content": [{
                //                                 "type": "text",
                //                                 "text": format!("Failed to read file: {}", error)
                //                             }],
                //                             "isError": true
                //                         })),

                //                         Err(error) => {
                //                             eprintln!("SSH task failed: {}", error);

                //                             Some(json!({
                //                                 "content": [{
                //                                     "type": "text",
                //                                     "text": "SSH task execution failed."
                //                                 }],
                //                                 "isError": true
                //                             }))
                //                         }
                //                     }
                //                 }

                //                 None => Some(json!({
                //                     "content": [{
                //                         "type": "text",
                //                         "text": format!(
                //                             "Project '{}' is not registered in ProjectRegistry.",
                //                             project_name
                //                         )
                //                     }],
                //                     "isError": true
                //                 })),
                //             }
                //         }

                //         Ok(None) => Some(json!({
                //             "content": [{
                //                 "type": "text",
                //                 "text": "No project registered for this session."
                //             }],
                //             "isError": true
                //         })),

                //         Err(error) => {
                //             eprintln!("Failed to get active project: {}", error);

                //             Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "Failed to retrieve active project from database."
                //                 }],
                //                 "isError": true
                //             }))
                //         }
                //     }
                // }

                //dinonaktifkan sementara
                // Some("project_registry") => {
                //     // 1. Pastikan MCP session tersedia.
                //     let Some(session_id) = session_id else {
                //         return Some(McpResponse {
                //             jsonrpc: "2.0".to_string(),
                //             id,
                //             result: Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "MCP session ID is required."
                //                 }],
                //                 "isError": true
                //             })),
                //             error: None,
                //         });
                //     };

                //     // 2. Ambil nama project dari argument client.
                //     let project_name = params
                //         .and_then(|p| p.get("arguments"))
                //         .and_then(|a| a.get("project_registry"))
                //         .and_then(|v| v.as_str());

                //     let Some(project_name) = project_name else {
                //         return Some(McpResponse {
                //             jsonrpc: "2.0".to_string(),
                //             id,
                //             result: Some(json!({
                //                 "content": [{
                //                     "type": "text",
                //                     "text": "Missing required argument: project_registry"
                //                 }],
                //                 "isError": true
                //             })),
                //             error: None,
                //         });
                //     };

                //     // 3. Validasi project di ProjectRegistry.
                //     match app_state.project_registry.get(project_name) {
                //         Some(_) => {
                //             // 4. Simpan project aktif ke PostgreSQL.
                //             match project_session_service::ProjectSessionStore::select_project(
                //                 &app_state.pool,
                //                 session_id,
                //                 project_name,
                //             )
                //             .await
                //             {
                //                 Ok(true) => Some(json!({
                //                     "content": [{
                //                         "type": "text",
                //                         "text": format!(
                //                             "Project '{}' successfully registered for this session.",
                //                             project_name
                //                         )
                //                     }],
                //                     "isError": false
                //                 })),

                //                 Ok(false) => Some(json!({
                //                     "content": [{
                //                         "type": "text",
                //                         "text": "MCP session is invalid or expired."
                //                     }],
                //                     "isError": true
                //                 })),

                //                 Err(error) => {
                //                     eprintln!("Failed to register project: {}", error);

                //                     Some(json!({
                //                         "content": [{
                //                             "type": "text",
                //                             "text": "Failed to register project in database."
                //                         }],
                //                         "isError": true
                //                     }))
                //                 }
                //             }
                //         }

                //         None => Some(json!({
                //             "content": [{
                //                 "type": "text",
                //                 "text": format!(
                //                     "Project '{}' is not registered in ProjectRegistry.",
                //                     project_name
                //                 )
                //             }],
                //             "isError": true
                //         })),
                //     }
                // }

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
