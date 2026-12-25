use crate::app_state::AppState;
use crate::dto::request::oauth_authorize_request::OAuthAuthorizeRequest;
use crate::dto::request::oauth_login_request::OAuthLoginRequest;
use crate::services::oauth_authorize_code_service::create_authorization_code;
use crate::services::oauth_authorize_service::validate_authorize_request;
use crate::services::owner_service::{find_owner_id, verify_owner_credentials};
use askama::Template;
use axum::{
    Form,
    extract::Query,
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Redirect},
};

const ISSUER: &str = "https://fajris-mac-mini.tail2fab46.ts.net";
const RESOURCE: &str = "https://fajris-mac-mini.tail2fab46.ts.net/mcp";

#[derive(Template)]
#[template(path = "oauth_login.html")]
struct OAuthLoginTemplate {
    client_id: String,
    redirect_uri: String,
    state: String,
    code_challenge: String,
    code_challenge_method: String,
    resource: String,
    scope: String,
}

pub async fn authorize(Query(request): Query<OAuthAuthorizeRequest>) -> impl IntoResponse {
    if let Err(error) = validate_authorize_request(&request, ISSUER, RESOURCE) {
        return (StatusCode::BAD_REQUEST, error).into_response();
    }

    let template = OAuthLoginTemplate {
        client_id: request.client_id,
        redirect_uri: request.redirect_uri,
        state: request.state,
        code_challenge: request.code_challenge,
        code_challenge_method: request.code_challenge_method,
        resource: request.resource,
        scope: request.scope,
    };

    match template.render() {
        Ok(html) => Html(html).into_response(),
        Err(error) => {
            eprintln!("Template error: {error:?}");

            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to render login page",
            )
                .into_response()
        }
    }
}

pub async fn login(
    State(app_state): State<AppState>,
    Form(request): Form<OAuthLoginRequest>,
) -> impl IntoResponse {
    let pool = &app_state.pool;

    // 1. Validasi kredensial owner
    let valid = match verify_owner_credentials(&pool, &request.username, &request.password).await {
        Ok(valid) => valid,
        Err(error) => {
            eprintln!("Owner authentication error: {error:?}");

            return (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error").into_response();
        }
    };

    if !valid {
        return (StatusCode::UNAUTHORIZED, "Invalid username or password").into_response();
    }

    // 2. Ambil user ID owner
    let user_id = match find_owner_id(&pool, &request.username).await {
        Ok(Some(id)) => id,
        Ok(None) => {
            return (StatusCode::UNAUTHORIZED, "Owner account not found").into_response();
        }
        Err(error) => {
            eprintln!("Find owner error: {error:?}");

            return (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error").into_response();
        }
    };

    // 3. Buat authorization code
    let code = match create_authorization_code(
        &pool,
        &request.client_id,
        user_id,
        &request.redirect_uri,
        &request.code_challenge,
        &request.resource,
        &request.scope,
    )
    .await
    {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Create authorization code error: {error:?}");

            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create authorization code",
            )
                .into_response();
        }
    };

    // 4. Redirect kembali ke OAuth client
    let redirect_url = match append_oauth_params(&request.redirect_uri, &code, &request.state) {
        Ok(url) => url,
        Err(_) => {
            return (StatusCode::BAD_REQUEST, "Invalid redirect URI").into_response();
        }
    };

    Redirect::to(&redirect_url).into_response()
}

fn append_oauth_params(
    redirect_uri: &str,
    code: &str,
    state: &str,
) -> Result<String, url::ParseError> {
    let mut url = url::Url::parse(redirect_uri)?;

    url.query_pairs_mut()
        .append_pair("code", code)
        .append_pair("state", state);

    Ok(url.to_string())
}
