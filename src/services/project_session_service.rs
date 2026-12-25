use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
pub struct ProjectSessionStore {
    sessions: Arc<RwLock<HashSet<String>>>,
    projects: Arc<RwLock<HashMap<String, String>>>,
}

impl ProjectSessionStore {
    // Membuat session baru
    pub async fn create_session(&self) -> String {
        let session_id = uuid::Uuid::new_v4().to_string();

        let mut sessions = self.sessions.write().await;
        sessions.insert(session_id.clone());

        session_id
    }

    // Memeriksa apakah session masih terdaftar
    pub async fn is_valid(&self, session_id: &str) -> bool {
        let sessions = self.sessions.read().await;
        sessions.contains(session_id)
    }

    // Memilih project untuk session
    pub async fn select(&self, session_id: String, project_name: String) {
        let mut projects = self.projects.write().await;
        projects.insert(session_id, project_name);
    }

    // Mengambil project berdasarkan session
    pub async fn get(&self, session_id: &str) -> Option<String> {
        let projects = self.projects.read().await;
        projects.get(session_id).cloned()
    }
}
