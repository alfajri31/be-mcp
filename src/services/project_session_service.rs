use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct ProjectSessionStore {
    sessions: Arc<RwLock<HashSet<String>>>,
    projects: Arc<RwLock<HashMap<String, String>>>,
}

impl ProjectSessionStore {
    // Membuat session baru
    // pub async fn create_session(&self) -> String {
    //     let session_id = uuid::Uuid::new_v4().to_string();

    //     let mut sessions = self.sessions.write().await;
    //     sessions.insert(session_id.clone());

    //     session_id
    // }

    // Membuat session baru
    pub async fn create_session(pool: &PgPool) -> Result<String, sqlx::Error> {
        let session_id = Uuid::new_v4().to_string();

        sqlx::query(
            r#"
        INSERT INTO mcp_sessions (session_id, expires_at)
        VALUES ($1, NOW() + INTERVAL '30 minutes')
        "#,
        )
        .bind(&session_id)
        .execute(pool)
        .await?;

        Ok(session_id)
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

    // Memvalidasi session dan memperbarui aktivitas
    pub async fn validate_session(pool: &PgPool, session_id: &str) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            r#"
        UPDATE mcp_sessions
        SET
            last_activity_at = NOW(),
            expires_at = NOW() + INTERVAL '30 minutes'
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
        )
        .bind(session_id)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    // Menyimpan project aktif
    pub async fn select_project(
        pool: &PgPool,
        session_id: &str,
        project_name: &str,
    ) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            r#"
        UPDATE mcp_sessions
        SET
            project_name = $2,
            last_activity_at = NOW(),
            expires_at = NOW() + INTERVAL '30 minutes'
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
        )
        .bind(session_id)
        .bind(project_name)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    // Mengambil project aktif
    pub async fn get_project(
        pool: &PgPool,
        session_id: &str,
    ) -> Result<Option<String>, sqlx::Error> {
        let result = sqlx::query_scalar::<_, Option<String>>(
            r#"
        SELECT project_name
        FROM mcp_sessions
        WHERE session_id = $1
          AND expires_at > NOW()
        "#,
        )
        .bind(session_id)
        .fetch_optional(pool)
        .await?;

        Ok(result.flatten())
    }
}
