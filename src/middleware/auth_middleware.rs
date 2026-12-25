use axum::{
    body::Body,
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::PgPool;

use crate::services::oauth_access_token_service::validate_access_token;

pub async fn require_bearer(
    State(pool): State<PgPool>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    // 1. Ambil Bearer token dari header
    let provided_token = request
        .headers()
        .get("Authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));

    let Some(token) = provided_token else {
        return (StatusCode::UNAUTHORIZED, "Missing bearer token").into_response();
    };

    // 2. Validasi token melalui database
    let access_token = match validate_access_token(&pool, token).await {
        Ok(Some(record)) => record,
        Ok(None) => {
            return (StatusCode::UNAUTHORIZED, "Invalid access token").into_response();
        }
        Err(error) => {
            println!("Token validation error: {:?}", error);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Token validation failed").into_response();
        }
    };

    // 3. Validasi resource MCP
    let expected_resource = match std::env::var("MCP_RESOURCE") {
        Ok(value) => value,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "MCP_RESOURCE is not configured",
            )
                .into_response();
        }
    };

    if access_token.resource != expected_resource {
        return (StatusCode::FORBIDDEN, "Invalid token resource").into_response();
    }

    // 4. Validasi scope
    if !access_token
        .scope
        .split_whitespace()
        .any(|s| s == "mcp:tools")
    {
        return (StatusCode::FORBIDDEN, "Insufficient scope").into_response();
    }

    // 5. Lanjutkan request
    request.extensions_mut().insert(access_token);

    next.run(request).await
}
