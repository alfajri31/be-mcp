use crate::config::project_ssh::ProjectSshConfig;
use crate::r#enum::remote_os::RemoteOs;
use ssh2::Session;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn test_connection(config: &ProjectSshConfig) -> Result<String, String> {
    let session = connect(config)?;
    check_project_root_with_session(&session, &config.root)
        .map(|_| format!("SSH berhasil. Root project tersedia: {}", config.root))
}

pub fn connect(config: &ProjectSshConfig) -> Result<Session, String> {
    // Membuat koneksi TCP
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

    // Membuat SSH session
    let mut session =
        Session::new().map_err(|error| format!("Gagal membuat SSH session: {error}"))?;

    session.set_tcp_stream(tcp);

    // SSH handshake
    session
        .handshake()
        .map_err(|error| format!("SSH handshake gagal: {error}"))?;

    // Login menggunakan username dan password
    session
        .userauth_password(&config.username, &config.password)
        .map_err(|error| format!("SSH authentication gagal: {error}"))?;

    if !session.authenticated() {
        return Err("SSH authentication tidak berhasil".to_string());
    }

    Ok(session)
}

pub fn execute_command(config: &ProjectSshConfig, command: &str) -> Result<String, String> {
    // 1. Cukup satu koneksi SSH.
    let session = connect(config)?;

    // 2. Deteksi OS menggunakan session yang sama.
    let remote_os = detect_remote_os_from_session(&session)?;

    // 3. Tentukan command berdasarkan OS.
    let full_command = match remote_os {
        RemoteOs::Linux | RemoteOs::MacOs => {
            format!("cd '{}' && {}", config.root, command)
        }

        RemoteOs::Windows => {
            let root = config.root.replace('"', "\\\"");
            format!("cmd.exe /C \"cd /d \\\"{}\\\" && {}\"", root, command)
        }

        RemoteOs::Unknown => {
            return Err("Sistem operasi remote tidak dikenali".to_string());
        }
    };

    // 4. Jalankan command.
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    channel
        .exec(&full_command)
        .map_err(|error| format!("Gagal menjalankan command: {error}"))?;

    // 5. Baca output.
    let mut output = String::new();

    channel
        .read_to_string(&mut output)
        .map_err(|error| format!("Gagal membaca output: {error}"))?;

    // 6. Tunggu command selesai.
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
    use std::path::Path;

    let session = connect(config)?;

    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    let root = Path::new(&config.root);

    let project_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nama root project tidak valid")?;

    let mut output = format!("{}/\n", project_name);

    fn read_directory(
        sftp: &ssh2::Sftp,
        directory: &Path,
        prefix: &str,
        depth: usize,
        output: &mut String,
    ) -> Result<(), String> {
        const MAX_DEPTH: usize = 4;

        const IGNORE: &[&str] = &[".git", "target", "node_modules", "__pycache__"];

        if depth >= MAX_DEPTH {
            return Ok(());
        }

        let entries = sftp
            .readdir(directory)
            .map_err(|error| format!("Gagal membaca direktori: {error}"))?;

        let mut entries: Vec<_> = entries
            .into_iter()
            .filter(|(path, _)| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| !IGNORE.contains(&name) && !name.starts_with(".env"))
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
                let extension = if is_last { "    " } else { "│   " };

                read_directory(
                    sftp,
                    path,
                    &format!("{}{}", prefix, extension),
                    depth + 1,
                    output,
                )?;
            }
        }

        Ok(())
    }

    read_directory(&sftp, root, "", 0, &mut output)?;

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

    let root = std::path::Path::new(root_path);
    let metadata = sftp
        .stat(root)
        .map_err(|error| format!("Root directory tidak ditemukan: {error}"))?;

    if !metadata.is_dir() {
        return Err(format!("Path bukan direktori: {root_path}"));
    }

    Ok(format!("Root directory tersedia: {root_path}"))
}

pub fn read_file(config: &ProjectSshConfig, file_path: &str) -> Result<String, String> {
    let relative_path = resolve_project_file_path(config, file_path)?;
    let remote_path = Path::new(&config.root).join(relative_path);

    let session = connect(config)?;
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
    let remote_path = Path::new(&config.root).join(relative_path);

    let session = connect(config)?;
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
    let remote_path = Path::new(&config.root).join(relative_path);

    let session = connect(config)?;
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

fn resolve_project_file_path(
    config: &ProjectSshConfig,
    file_path: &str,
) -> Result<PathBuf, String> {
    let project_name = Path::new(&config.root)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "Nama root project tidak valid".to_string())?;

    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }

    let prefix = format!("{project_name}/");
    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan: {prefix}"))?;

    let segments: Vec<&str> = relative_path.split('/').collect();

    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err("Invalid file path".to_string());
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
    use std::io::Read;

    // Percobaan pertama: Linux dan macOS.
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

    // Percobaan kedua: Windows.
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
