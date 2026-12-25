use crate::dto::request::oauth_token_request::OAuthTokenRequest;
use crate::dto::response::oauth_token_response::OAuthTokenResponse;
use crate::services::oauth_authorize_code_service::exchange_authorization_code;
use axum::{Form, Json, extract::State, http::StatusCode, response::IntoResponse};
use serde::Serialize;

use crate::app_state::AppState;

#[derive(Serialize)]
struct OAuthTokenError {
    error: String,
    error_description: String,
}

pub async fn token(
    State(app_state): State<AppState>,
    Form(request): Form<OAuthTokenRequest>,
) -> impl IntoResponse {
    let pool = &app_state.pool;
    if request.grant_type != "authorization_code" {
        return (
            StatusCode::BAD_REQUEST,
            Json(OAuthTokenError {
                error: "unsupported_grant_type".to_string(),
                error_description: "Unsupported grant type".to_string(),
            }),
        )
            .into_response();
    }

    let result = exchange_authorization_code(
        &pool,
        &request.code,
        &request.client_id,
        &request.redirect_uri,
        &request.resource,
        &request.code_verifier,
    )
    .await;

    match result {
        Ok(Some((access_token, scope))) => {
            let response = OAuthTokenResponse {
                access_token,
                token_type: "Bearer".to_string(),
                expires_in: 3600,
                scope,
            };

            (StatusCode::OK, Json(response)).into_response()
        }

        Ok(None) => (
            StatusCode::BAD_REQUEST,
            Json(OAuthTokenError {
                error: "invalid_grant".to_string(),
                error_description: "Authorization code is invalid or expired".to_string(),
            }),
        )
            .into_response(),

        Err(error) => {
            eprintln!("Token exchange error: {error:?}");

            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(OAuthTokenError {
                    error: "server_error".to_string(),
                    error_description: "Internal server error".to_string(),
                }),
            )
                .into_response()
        }
    }
}
