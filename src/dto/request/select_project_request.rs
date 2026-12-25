use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct SelectProjectRequest {
    pub project_name: String,
}
