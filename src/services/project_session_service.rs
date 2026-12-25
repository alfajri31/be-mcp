use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
pub struct ProjectSessionStore {
    sessions: Arc<RwLock<HashMap<String, String>>>,
}

impl ProjectSessionStore {
    pub async fn select(&self, session_id: String, project_name: String) {
        let mut sessions = self.sessions.write().await;

        sessions.insert(session_id, project_name);
    }

    pub async fn get(&self, session_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;

        sessions.get(session_id).cloned()
    }
}
