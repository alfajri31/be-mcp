use axum::Json;
use serde_json::{Value, json};

const ISSUER: &str = "https://fajris-mac-mini.tail2fab46.ts.net";

const RESOURCE: &str = "https://fajris-mac-mini.tail2fab46.ts.net/mcp";

pub async fn authorization_server_metadata() -> Json<Value> {
    Json(json!({
        "issuer": ISSUER,
        "authorization_endpoint" : format!("{}/authorize", ISSUER),
        "token_endpoint" : format!("{}/token",ISSUER),
        "response_types_supported": ["code"],
        "grant_types_supported" : ["authorization_code"],
        "token_endpoint_auth_methods_supported" :["none"],
        "code_challenge_methods_supported" : ["S256"],
        "scopes_supported" : ["mcp:tools"],
        "client_id_metadata_document_supported" : false,
        "authorization_response_iss_parameter_supported" : false
    }))
}

pub async fn protected_resource_metadata() -> Json<Value> {
    Json(json!({
        "resource" : RESOURCE,
        "authorization_servers" : [ISSUER],
        "bearer_methods_supported" : ["header"],
        "scopes_supported" : ["mcp:tools"]
    }))
}
