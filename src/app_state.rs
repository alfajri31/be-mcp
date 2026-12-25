use sqlx::PgPool;

use crate::config::project_ssh::ProjectRegistry;
use crate::services::project_session_service::ProjectSessionStore;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub project_registry: std::sync::Arc<ProjectRegistry>,
    pub project_sessions: ProjectSessionStore,
}
