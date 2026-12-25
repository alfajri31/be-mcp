use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct McpError {
    pub code: i32,
    pub message: String,
}
