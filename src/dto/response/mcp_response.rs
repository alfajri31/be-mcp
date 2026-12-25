use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Serialize)]
pub struct McpResponse {
    pub jsonrpc: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<McpErrorResponse>,
}

#[derive(Debug, Serialize)]
pub struct McpErrorResponse {
    pub code: i32,
    pub message: String,
}
