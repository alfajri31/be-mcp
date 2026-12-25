use crate::config::project_ssh::ProjectRegistry;

pub fn select_project(registry: &ProjectRegistry, project_name: &str) -> Result<String, String> {
    match registry.get(project_name) {
        Some(_) => Ok(format!("Project {} berhasil ditemukan", project_name)),
        None => Err(format!("Project {} tidak ditemukan", project_name)),
    }
}
