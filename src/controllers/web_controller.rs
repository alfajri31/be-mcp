use askama::Template;
use axum::response::Html;

#[derive(Template)]
#[template(path = "index.html")]
struct IndexTemplate;

pub async fn index() -> Html<String> {
    Html(
        IndexTemplate
            .render()
            .expect("Failed to render index template"),
    )
}
