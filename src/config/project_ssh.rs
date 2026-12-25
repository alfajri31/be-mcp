use std::env;

#[derive(Debug, Clone)]
pub struct ProjectSshConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub root: String,
}

impl ProjectSshConfig {
    pub fn load_be_mcp() -> Result<Self, String> {
        let host = env::var("PROJECT_BE_MCP_HOST")
            .map_err(|_| "PROJECT_BE_MCP_HOST belum dikonfigurasi".to_string())?;

        let port = env::var("PROJECT_BE_MCP_PORT")
            .map_err(|_| "PROJECT_BE_MCP_PORT belum dikonfigurasi".to_string())?
            .parse::<u16>()
            .map_err(|_| "PROJECT_BE_MCP_PORT harus berupa angka".to_string())?;

        let username = env::var("PROJECT_BE_MCP_USER")
            .map_err(|_| "PROJECT_BE_MCP_USER belum dikonfigurasi".to_string())?;

        let password = env::var("PROJECT_BE_MCP_PASSWORD")
            .map_err(|_| "PROJECT_BE_MCP_PASSWORD belum dikonfigurasi".to_string())?;

        let root = env::var("PROJECT_BE_MCP_ROOT")
            .map_err(|_| "PROJECT_BE_MCP_ROOT belum dikonfigurasi".to_string())?;

        Ok(Self {
            host,
            port,
            username,
            password,
            root,
        })
    }
}
