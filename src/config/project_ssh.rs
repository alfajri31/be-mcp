use std::collections::HashMap;
use std::env;

#[derive(Clone)]
pub struct ProjectSshConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub root: String,
    /// Directory names excluded from project browsing and file operations.
    pub folder_exclude: Vec<String>,
}

#[derive(Default)]
pub struct ProjectRegistry {
    pub projects: HashMap<String, ProjectSshConfig>,
}

impl ProjectRegistry {
    pub fn load_from_env() -> Result<Self, String> {
        let mut projects = HashMap::new();

        // Cari semua konfigurasi project yang memiliki variabel HOST.
        for (key, _) in env::vars() {
            let Some(project_key) = key
                .strip_prefix("PROJECT_")
                .and_then(|value| value.strip_suffix("_HOST"))
            else {
                continue;
            };

            let project_name = project_key.to_lowercase().replace('_', "-");

            let host = read_env(&format!("PROJECT_{project_key}_HOST"))?;

            let port = read_env(&format!("PROJECT_{project_key}_PORT"))?
                .parse::<u16>()
                .map_err(|_| format!("Port project {project_name} harus berupa angka"))?;

            let username = read_env(&format!("PROJECT_{project_key}_USER"))?;
            let password = read_env(&format!("PROJECT_{project_key}_PASSWORD"))?;
            let root = read_env(&format!("PROJECT_{project_key}_ROOT"))?;
            let folder_exclude = env::var(format!("PROJECT_{project_key}_FOLDER_EXCLUDE"))
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect();

            projects.insert(
                project_name,
                ProjectSshConfig {
                    host,
                    port,
                    username,
                    password,
                    root,
                    folder_exclude,
                },
            );
        }

        if projects.is_empty() {
            return Err("Tidak ada konfigurasi SSH project ditemukan".to_string());
        }

        Ok(Self { projects })
    }

    pub fn get(&self, project_name: &str) -> Option<&ProjectSshConfig> {
        self.projects.get(project_name)
    }

    pub fn list(&self) -> Vec<&String> {
        self.projects.keys().collect()
    }
}

fn read_env(key: &str) -> Result<String, String> {
    env::var(key).map_err(|_| format!("{key} belum dikonfigurasi"))
}
