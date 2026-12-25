use crate::dto::request::oauth_authorize_request::OAuthAuthorizeRequest;

pub fn validate_authorize_request(
    request: &OAuthAuthorizeRequest,
    issuer: &str,
    expected_resource: &str,
) -> Result<(), String> {
    if request.response_type != "code" {
        return Err("Unsupported response_type".to_string());
    }

    if request.client_id.trim().is_empty() {
        return Err("client_id is required".to_string());
    }

    if request.redirect_uri.trim().is_empty() {
        return Err("redirect_uri is required".to_string());
    }

    if request.state.trim().is_empty() {
        return Err("state is required".to_string());
    }

    if request.code_challenge.trim().is_empty() {
        return Err("code_challenge is required".to_string());
    }

    if request.code_challenge_method != "S256" {
        return Err("Only S256 is supported".to_string());
    }

    if request.resource != expected_resource {
        return Err("Invalid resource".to_string());
    }

    if request.scope != "mcp:tools" {
        return Err("Unsupported scope".to_string());
    }

    let _ = issuer;

    Ok(())
}
