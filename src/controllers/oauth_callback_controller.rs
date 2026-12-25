use axum::{extract::Query, response::Html};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

pub async fn callback(Query(params): Query<OAuthCallbackQuery>) -> Html<String> {
    let html = match params.error {
        Some(error) => format!("<h1>OAuth Failed</h1><p>{}</p>", error),
        None => format!(
            "<h1>OAuth Success</h1>\
             <p>Authorization code received:</p>\
             <pre>{}</pre>\
             <p>State: {}</p>",
            params.code.unwrap_or_default(),
            params.state.unwrap_or_default()
        ),
    };

    Html(html)
}
