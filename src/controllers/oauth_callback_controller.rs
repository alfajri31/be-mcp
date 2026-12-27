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
        Some(error) => format!("<h1>OAuth Failed</h1><p>{}</p>", escape_html(&error)),
        None => format!(
            "<h1>OAuth Success</h1>\
             <p>Authorization code received:</p>\
             <pre>{}</pre>\
             <p>State: {}</p>",
            escape_html(params.code.as_deref().unwrap_or_default()),
            escape_html(params.state.as_deref().unwrap_or_default())
        ),
    };

    Html(html)
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}
