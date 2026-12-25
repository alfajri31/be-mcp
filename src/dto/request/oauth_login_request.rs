use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct OAuthLoginRequest {
    pub username: String,
    pub password: String,

    pub client_id: String,
    pub redirect_uri: String,
    pub state: String,
    pub code_challenge: String,
    pub resource: String,
    pub scope: String,
}
