use crate::config::project_ssh::ProjectSshConfig;
use crate::r#enum::remote_os::RemoteOs;
use ssh2::Session;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_FOLDER_EXCLUDE: &[&str] = &[".git", "target", "__pycache__"];

fn path_segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

fn valid_rule_segments(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() || path.contains('\\') {
        return None;
    }
    let segments: Vec<&str> = path.split('/').collect();
    if segments.iter().any(|part| {
        part.is_empty() || *part == "." || *part == ".." || part.contains(':') || part.contains('*')
    }) {
        return None;
    }
    Some(segments)
}

// Rules without /* hide the directory itself and everything below it.
fn is_folder_excluded(config: &ProjectSshConfig, relative_path: &str) -> bool {
    let segments = path_segments(relative_path);

    if segments
        .iter()
        .any(|segment| DEFAULT_FOLDER_EXCLUDE.contains(segment))
    {
        return true;
    }

    // node_modules is excluded by default, but an explicit node_modules/* rule
    // overrides that default so the directory itself can remain visible.
    let has_node_modules_contents_rule = config.folder_exclude.iter().any(|configured| {
        let configured = configured.trim().trim_matches('/');
        let Some(base_path) = configured.strip_suffix("/*") else {
            return false;
        };
        let Some(base_segments) = valid_rule_segments(base_path) else {
            return false;
        };
        if base_segments.len() == 1 {
            segments.iter().any(|segment| segment == &base_segments[0])
        } else {
            segments.starts_with(&base_segments)
        }
    });

    if segments.contains(&"node_modules") && !has_node_modules_contents_rule {
        return true;
    }

    config.folder_exclude.iter().any(|configured| {
        let configured = configured.trim().trim_matches('/');
        if configured.ends_with("/*") {
            return false;
        }
        let Some(excluded_segments) = valid_rule_segments(configured) else {
            return false;
        };

        if excluded_segments.len() == 1 {
            segments
                .iter()
                .any(|segment| segment == &excluded_segments[0])
        } else {
            segments.starts_with(&excluded_segments)
        }
    })
}

// Rules ending in /* keep the directory visible but hide its contents.
fn is_folder_contents_excluded(config: &ProjectSshConfig, relative_path: &str) -> bool {
    let segments = path_segments(relative_path);

    config.folder_exclude.iter().any(|configured| {
        let configured = configured.trim().trim_matches('/');
        let Some(base_path) = configured.strip_suffix("/*") else {
            return false;
        };
        let Some(base_segments) = valid_rule_segments(base_path) else {
            return false;
        };

        if segments.len() < base_segments.len() {
            return false;
        }

        if base_segments.len() == 1 {
            segments
                .iter()
                .position(|segment| segment == &base_segments[0])
                .is_some()
        } else {
            segments.starts_with(&base_segments)
        }
    })
}

pub fn test_connection(config: &ProjectSshConfig) -> Result<String, String> {
    let session = connect(config)?;
    check_project_root_with_session(&session, &config.root)
        .map(|_| format!("SSH berhasil. Root project tersedia: {}", config.root))
}

pub fn connect(config: &ProjectSshConfig) -> Result<Session, String> {
    let address = format!("{}:{}", config.host, config.port);
    let socket_address = address
        .to_socket_addrs()
        .map_err(|error| format!("Alamat SSH tidak valid: {error}"))?
        .next()
        .ok_or_else(|| "Alamat SSH tidak ditemukan".to_string())?;
    let tcp = TcpStream::connect_timeout(&socket_address, Duration::from_secs(5))
        .map_err(|error| format!("Gagal menghubungi SSH: {error}"))?;
    tcp.set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|error| format!("Gagal mengatur write timeout: {error}"))?;
    let mut session =
        Session::new().map_err(|error| format!("Gagal membuat SSH session: {error}"))?;
    session.set_tcp_stream(tcp);
    session
        .handshake()
        .map_err(|error| format!("SSH handshake gagal: {error}"))?;
    session
        .userauth_password(&config.username, &config.password)
        .map_err(|error| format!("SSH authentication gagal: {error}"))?;
    if !session.authenticated() {
        return Err("SSH authentication tidak berhasil".to_string());
    }
    Ok(session)
}

pub fn execute_command(config: &ProjectSshConfig, command: &str) -> Result<String, String> {
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let full_command = match remote_os {
        RemoteOs::Linux => format!("(cd '{}' && {}) 2>&1", config.root, command),
        // NVM is commonly initialized from ~/.zshrc. SSH channel.exec starts a
        // non-interactive shell, so load the user's login/interactive Zsh config.
        RemoteOs::MacOs => format!("zsh -lic \"cd '{}' && {}\" 2>&1", config.root, command),
        RemoteOs::Windows => {
            if config.root.contains('"') {
                return Err(
                    "Root project Windows tidak boleh mengandung karakter kutip".to_string()
                );
            }
            format!("cd /d \"{}\" && {} 2>&1", config.root, command)
        }
        RemoteOs::Unknown => {
            return Err("Sistem operasi remote tidak dikenali".to_string());
        }
    };
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;
    channel
        .exec(&full_command)
        .map_err(|error| format!("Gagal menjalankan command: {error}"))?;
    let mut output = String::new();
    channel
        .read_to_string(&mut output)
        .map_err(|error| format!("Gagal membaca output: {error}"))?;
    channel
        .wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;
    let exit_status = channel
        .exit_status()
        .map_err(|error| format!("Gagal membaca exit status: {error}"))?;
    if exit_status != 0 {
        return Err(format!(
            "Command gagal dengan exit status {exit_status}: {output}"
        ));
    }
    Ok(output)
}

pub fn read_project_structure(config: &ProjectSshConfig) -> Result<String, String> {
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let root = build_remote_root_path(&config.root, &remote_os)?;
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let project_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nama root project tidak valid")?;
    let mut output = format!("{}/\n", project_name);

    fn read_directory(
        sftp: &ssh2::Sftp,
        directory: &Path,
        prefix: &str,
        relative_directory: &str,
        depth: usize,
        output: &mut String,
        config: &ProjectSshConfig,
    ) -> Result<(), String> {
        const MAX_DEPTH: usize = 4;
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        let entries = sftp
            .readdir(directory)
            .map_err(|error| format!("Gagal membaca direktori: {error}"))?;
        let mut entries: Vec<_> = entries
            .into_iter()
            .filter(|(path, stat)| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| {
                        let relative_path = if relative_directory.is_empty() {
                            name.to_string()
                        } else {
                            format!("{relative_directory}/{name}")
                        };
                        !(stat.is_dir() && is_folder_excluded(config, &relative_path))
                            && !name.starts_with(".env")
                    })
                    .unwrap_or(false)
            })
            .collect();
        entries.sort_by_key(|(path, stat)| {
            let is_file = stat.is_file();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_lowercase();
            (is_file, name)
        });
        for (index, (path, stat)) in entries.iter().enumerate() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("unknown");
            let is_last = index == entries.len() - 1;
            let branch = if is_last { "└── " } else { "├── " };
            let is_directory = stat.is_dir();
            output.push_str(&format!(
                "{}{}{}{}\n",
                prefix,
                branch,
                name,
                if is_directory { "/" } else { "" }
            ));
            if is_directory {
                let child_relative_path = if relative_directory.is_empty() {
                    name.to_string()
                } else {
                    format!("{relative_directory}/{name}")
                };
                if is_folder_contents_excluded(config, &child_relative_path) {
                    continue;
                }
                let extension = if is_last { "    " } else { "│   " };
                read_directory(
                    sftp,
                    path,
                    &format!("{}{}", prefix, extension),
                    &child_relative_path,
                    depth + 1,
                    output,
                    config,
                )?;
            }
        }
        Ok(())
    }

    read_directory(&sftp, &root, "", "", 0, &mut output, config)?;
    Ok(output)
}

pub fn check_project_root(config: &ProjectSshConfig) -> Result<String, String> {
    let session = connect(config)?;
    check_project_root_with_session(&session, &config.root)
}

fn check_project_root_with_session(session: &Session, root_path: &str) -> Result<String, String> {
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let remote_os = detect_remote_os_from_session(session)?;
    let root = build_remote_root_path(root_path, &remote_os)?;
    let metadata = sftp
        .stat(&root)
        .map_err(|error| format!("Root directory tidak ditemukan: {error}"))?;
    if !metadata.is_dir() {
        return Err(format!("Path bukan direktori: {root_path}"));
    }
    Ok(format!("Root directory tersedia: {root_path}"))
}

pub fn read_file(config: &ProjectSshConfig, file_path: &str) -> Result<String, String> {
    let relative_path = resolve_project_file_path(config, file_path)?;
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let remote_path = build_remote_root_path(&config.root, &remote_os)?.join(relative_path);
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let mut file = sftp
        .open(&remote_path)
        .map_err(|error| format!("Gagal membuka file: {error}"))?;
    let mut content = String::new();
    file.read_to_string(&mut content)
        .map_err(|error| format!("Gagal membaca isi file: {error}"))?;
    Ok(content)
}

pub fn replace_file(
    config: &ProjectSshConfig,
    file_path: &str,
    content: &str,
) -> Result<String, String> {
    let relative_path = resolve_project_file_path(config, file_path)?;
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let remote_path = build_remote_root_path(&config.root, &remote_os)?.join(relative_path);
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let metadata = sftp
        .stat(&remote_path)
        .map_err(|error| format!("File tidak ditemukan: {error}"))?;
    if !metadata.is_file() {
        return Err(format!("Path bukan file: {file_path}"));
    }
    let mut file = sftp
        .create(&remote_path)
        .map_err(|error| format!("Gagal membuka file: {error}"))?;
    file.write_all(content.as_bytes())
        .map_err(|error| format!("Gagal menulis file: {error}"))?;
    file.flush()
        .map_err(|error| format!("Gagal menyimpan file: {error}"))?;
    Ok(format!("File berhasil diperbarui: {file_path}"))
}

pub fn add_file(
    config: &ProjectSshConfig,
    file_path: &str,
    content: &str,
) -> Result<String, String> {
    let relative_path = resolve_project_file_path(config, file_path)?;
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let remote_path = build_remote_root_path(&config.root, &remote_os)?.join(relative_path);
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let mut file = sftp
        .open_mode(
            &remote_path,
            ssh2::OpenFlags::WRITE | ssh2::OpenFlags::CREATE | ssh2::OpenFlags::EXCLUSIVE,
            0o644,
            ssh2::OpenType::File,
        )
        .map_err(|error| format!("Gagal membuat file: {error}"))?;
    file.write_all(content.as_bytes())
        .map_err(|error| format!("Gagal menulis file: {error}"))?;
    file.flush()
        .map_err(|error| format!("Gagal menyimpan file: {error}"))?;
    Ok(format!("File berhasil dibuat: {file_path}"))
}

pub fn add_folder(config: &ProjectSshConfig, folder_path: &str) -> Result<String, String> {
    let relative_path = resolve_project_file_path(config, folder_path)?;
    let session = connect(config)?;
    let remote_os = detect_remote_os_from_session(&session)?;
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;
    let mut current_path = build_remote_root_path(&config.root, &remote_os)?;
    for segment in relative_path.components() {
        let std::path::Component::Normal(name) = segment else {
            return Err("Invalid folder path".to_string());
        };
        current_path.push(name);
        match sftp.stat(&current_path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => {
                return Err(format!(
                    "Path sudah ada tetapi bukan direktori: {}",
                    current_path.display()
                ));
            }
            Err(_) => {
                sftp.mkdir(&current_path, 0o755).map_err(|error| {
                    format!("Gagal membuat folder {}: {error}", current_path.display())
                })?;
            }
        }
    }
    Ok(format!("Folder berhasil dibuat: {folder_path}"))
}

fn build_remote_root_path(root: &str, remote_os: &RemoteOs) -> Result<PathBuf, String> {
    let normalized_root = root.replace('\\', "/");
    if normalized_root.trim().is_empty() {
        return Err("Root project tidak boleh kosong".to_string());
    }
    let remote_root = match remote_os {
        RemoteOs::Windows => {
            let is_drive_path = normalized_root.as_bytes().get(1) == Some(&b':');
            if is_drive_path {
                format!("/{}", normalized_root)
            } else {
                normalized_root
            }
        }
        RemoteOs::Linux | RemoteOs::MacOs => normalized_root,
        RemoteOs::Unknown => {
            return Err("Sistem operasi remote tidak dikenali".to_string());
        }
    };
    Ok(PathBuf::from(remote_root))
}

fn resolve_project_file_path(
    config: &ProjectSshConfig,
    file_path: &str,
) -> Result<PathBuf, String> {
    let normalized_root = config.root.replace('\\', "/");
    let project_name = normalized_root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "Nama root project tidak valid".to_string())?;
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }
    let prefix = format!("{}/", project_name);
    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan: {prefix}"))?;
    let segments: Vec<&str> = relative_path.split('/').collect();
    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err("Invalid file path".to_string());
    }
    if is_folder_excluded(config, relative_path)
        || is_folder_contents_excluded(config, relative_path)
    {
        return Err(format!(
            "Akses ke folder yang dikecualikan tidak diizinkan: {relative_path}"
        ));
    }
    let relative_path = Path::new(relative_path);
    if relative_path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("Invalid file path".to_string());
    }
    Ok(relative_path.to_path_buf())
}

pub fn detect_remote_os(config: &ProjectSshConfig) -> Result<RemoteOs, String> {
    let session = connect(config)?;
    detect_remote_os_from_session(&session)
}

fn detect_remote_os_from_session(session: &ssh2::Session) -> Result<RemoteOs, String> {
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;
    if channel.exec("uname -s").is_ok() {
        let mut output = String::new();
        channel
            .read_to_string(&mut output)
            .map_err(|error| format!("Gagal membaca hasil deteksi: {error}"))?;
        channel
            .wait_close()
            .map_err(|error| format!("Gagal menutup channel: {error}"))?;
        let exit_status = channel
            .exit_status()
            .map_err(|error| format!("Gagal membaca status perintah: {error}"))?;
        if exit_status == 0 {
            match output.trim() {
                "Linux" => return Ok(RemoteOs::Linux),
                "Darwin" => return Ok(RemoteOs::MacOs),
                _ => {}
            }
        }
    }
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;
    if channel.exec("cmd.exe /c ver").is_ok() {
        let mut output = String::new();
        channel
            .read_to_string(&mut output)
            .map_err(|error| format!("Gagal membaca hasil deteksi Windows: {error}"))?;
        channel
            .wait_close()
            .map_err(|error| format!("Gagal menutup channel: {error}"))?;
        let exit_status = channel
            .exit_status()
            .map_err(|error| format!("Gagal membaca status perintah: {error}"))?;
        if exit_status == 0 && output.contains("Windows") {
            return Ok(RemoteOs::Windows);
        }
    }
    Ok(RemoteOs::Unknown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config(folder_exclude: Vec<String>) -> ProjectSshConfig {
        ProjectSshConfig {
            host: "localhost".to_string(),
            port: 22,
            username: "test".to_string(),
            password: "test".to_string(),
            root: "/workspace/be-mcp".to_string(),
            folder_exclude,
        }
    }

    #[test]
    fn rejects_configured_excluded_folder() {
        let config = test_config(vec!["vendor".to_string(), "dist".to_string()]);
        let result = resolve_project_file_path(&config, "be-mcp/vendor/library/file.rs");
        assert!(result.is_err());
    }

    #[test]
    fn rejects_default_excluded_folder() {
        let config = test_config(Vec::new());
        let result = resolve_project_file_path(&config, "be-mcp/target/debug/file");
        assert!(result.is_err());
    }

    #[test]
    fn allows_path_outside_excluded_folders() {
        let config = test_config(vec!["vendor".to_string()]);
        let result = resolve_project_file_path(&config, "be-mcp/src/main.rs");
        assert!(result.is_ok());
    }

    #[test]
    fn rejects_configured_nested_relative_path() {
        let config = test_config(vec!["frontend/node_modules".to_string()]);
        assert!(
            resolve_project_file_path(&config, "be-mcp/frontend/node_modules/package/index.js")
                .is_err()
        );
    }

    #[test]
    fn allows_same_folder_name_in_different_location() {
        let config = test_config(vec!["frontend/vendor_cache".to_string()]);
        assert!(
            resolve_project_file_path(&config, "be-mcp/backend/vendor_cache/package/index.js")
                .is_ok()
        );
    }

    #[test]
    fn rejects_global_folder_name_at_any_depth() {
        let config = test_config(vec!["node_modules".to_string()]);
        assert!(
            resolve_project_file_path(&config, "be-mcp/apps/web/node_modules/package/index.js")
                .is_err()
        );
    }

    #[test]
    fn wildcard_keeps_folder_visible_but_hides_contents() {
        let config = test_config(vec!["node_modules/*".to_string()]);
        assert!(!is_folder_excluded(&config, "apps/web/node_modules"));
        assert!(is_folder_contents_excluded(
            &config,
            "apps/web/node_modules"
        ));
        assert!(is_folder_contents_excluded(
            &config,
            "apps/web/node_modules/package/index.js"
        ));
        assert!(
            resolve_project_file_path(&config, "be-mcp/apps/web/node_modules/package/index.js")
                .is_err()
        );
    }

    #[test]
    fn nested_wildcard_only_matches_configured_location() {
        let config = test_config(vec!["frontend/node_modules/*".to_string()]);
        assert!(!is_folder_excluded(&config, "frontend/node_modules"));
        assert!(is_folder_contents_excluded(
            &config,
            "frontend/node_modules"
        ));
        assert!(
            resolve_project_file_path(&config, "be-mcp/frontend/node_modules/pkg/index.js")
                .is_err()
        );
        assert!(
            resolve_project_file_path(&config, "be-mcp/backend/node_modules/pkg/index.js").is_err()
        );
    }
}
