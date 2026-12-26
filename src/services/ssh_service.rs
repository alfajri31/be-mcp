use crate::config::project_ssh::ProjectSshConfig;
use ssh2::Session;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub fn test_connection(config: &ProjectSshConfig) -> Result<String, String> {
    // Membuka koneksi TCP ke SSH server
    let tcp = TcpStream::connect((config.host.as_str(), config.port))
        .map_err(|error| format!("Gagal menghubungi SSH: {error}"))?;

    // Membuat SSH session
    let mut session =
        ssh2::Session::new().map_err(|error| format!("Gagal membuat SSH session: {error}"))?;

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

    // Periksa apakah root project tersedia
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    let command = format!(
        "test -d '{}' && echo ROOT_OK || echo ROOT_NOT_FOUND",
        config.root
    );

    channel
        .exec(&command)
        .map_err(|error| format!("Gagal menjalankan perintah: {error}"))?;

    let mut output = String::new();

    channel
        .read_to_string(&mut output)
        .map_err(|error| format!("Gagal membaca output: {error}"))?;

    channel
        .wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;

    if !output.contains("ROOT_OK") {
        return Err(format!("Root project tidak ditemukan: {}", config.root));
    }

    Ok(format!(
        "SSH berhasil. Root project tersedia: {}",
        config.root
    ))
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
    // Membuat koneksi SSH
    let session = connect(config)?;

    // Membuka SSH channel
    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    // Menjalankan command
    // Masuk ke root project dan menjalankan command
    let full_command = format!("cd '{}' && {}", config.root, command);

    channel
        .exec(&full_command)
        .map_err(|error| format!("Gagal menjalankan command: {error}"))?;

    // Membaca output
    let mut output = String::new();

    channel
        .read_to_string(&mut output)
        .map_err(|error| format!("Gagal membaca output: {error}"))?;

    // Menunggu command selesai
    channel
        .wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;

    // Memeriksa exit status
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
    let project_name = config
        .root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("project");

    let command = r#"python3 -c '
import os

ROOT = "."
MAX_DEPTH = 4
IGNORE = {".git", "target", "node_modules", "__pycache__"}
IGNORE_FILES = {".env", ".env.local"}

def show_tree(directory, prefix="", depth=0):
    if depth >= MAX_DEPTH:
        return

    try:
        entries = sorted(
            [
                name for name in os.listdir(directory)
                if name not in IGNORE
                and name not in IGNORE_FILES
                and not name.startswith(".env.")
            ],
            key=lambda name: (
                not os.path.isdir(os.path.join(directory, name)),
                name.lower()
            )
        )
    except PermissionError:
        return

    for index, name in enumerate(entries):
        path = os.path.join(directory, name)
        is_last = index == len(entries) - 1
        branch = "└── " if is_last else "├── "
        print(prefix + branch + name + ("/" if os.path.isdir(path) else ""))

        if os.path.isdir(path):
            extension = "    " if is_last else "│   "
            show_tree(path, prefix + extension, depth + 1)
show_tree(ROOT)
'"#;

    let output = execute_command(config, command)?;

    Ok(format!("{}/\n{}", project_name, output))
}

pub fn check_project_root(config: &ProjectSshConfig) -> Result<String, String> {
    let output = execute_command(config, "pwd")?;

    let actual_root = output.trim();

    if actual_root.is_empty() {
        return Err("Root directory tidak ditemukan".to_string());
    }

    Ok(format!("Root directory tersedia: {}", actual_root))
}

pub fn read_file(config: &ProjectSshConfig, file_path: &str) -> Result<String, String> {
    // 1. Ambil nama root project.
    let project_name = config
        .root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("project");

    // 2. Validasi input.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }

    // 3. Pastikan path diawali nama root project.
    let prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan nama project: {}", prefix))?;

    // 4. Validasi setiap bagian path.
    let path = std::path::Path::new(relative_path);

    if path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("Invalid file path".to_string());
    }

    // 5. Koneksi SSH.
    let session = connect(config)?;

    let mut channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    // 6. Baca file berdasarkan root project.
    let command = format!(
        "cd '{}' && cat -- '{}'",
        config.root.replace('\'', "'\\''"),
        relative_path.replace('\'', "'\\''")
    );

    channel
        .exec(&command)
        .map_err(|error| format!("Gagal membaca file: {error}"))?;

    let mut content = String::new();

    channel
        .read_to_string(&mut content)
        .map_err(|error| format!("Gagal mengambil isi file: {error}"))?;

    channel
        .wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;

    let exit_status = channel
        .exit_status()
        .map_err(|error| format!("Gagal membaca exit status: {error}"))?;

    if exit_status != 0 {
        return Err(format!("Gagal membaca file '{}'", file_path));
    }

    Ok(content)
}

pub fn replace_file(
    config: &ProjectSshConfig,
    file_path: &str,
    content: &str,
) -> Result<String, String> {
    // 1. Validasi path.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }

    // 2. Ambil nama root project.
    let project_name = config
        .root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("project");

    // 3. Pastikan path diawali nama project.
    let prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan: {}", prefix))?;

    // 4. Validasi setiap komponen path.
    let path = std::path::Path::new(relative_path);

    if path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("Invalid file path".to_string());
    }

    // 5. Buat koneksi SSH.
    let session = connect(config)?;

    // 6. Pastikan file sudah ada dan merupakan regular file.
    let escaped_root = config.root.replace('\'', "'\\''");
    let escaped_path = relative_path.replace('\'', "'\\''");

    let check_command = format!("cd '{}' && test -f '{}'", escaped_root, escaped_path);

    let mut check_channel = session
        .channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    check_channel
        .exec(&check_command)
        .map_err(|error| format!("Gagal memeriksa file: {error}"))?;

    // Tunggu remote command selesai dan channel mencapai EOF.
    let mut command_output = String::new();

    check_channel
        .read_to_string(&mut command_output)
        .map_err(|error| format!("Gagal membaca output command: {error}"))?;

    check_channel
        .wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;

    let exit_status = check_channel
        .exit_status()
        .map_err(|error| format!("Gagal membaca exit status: {error}"))?;

    if exit_status != 0 {
        return Err(format!("File tidak ditemukan: {}", file_path));
    }

    // 7. Buka SFTP.
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    let remote_path = std::path::Path::new(&config.root).join(relative_path);

    // 8. Tulis isi baru ke file.
    let mut remote_file = sftp
        .create(&remote_path)
        .map_err(|error| format!("Gagal membuka file untuk ditulis: {error}"))?;

    remote_file
        .write_all(content.as_bytes())
        .map_err(|error| format!("Gagal mengganti isi file: {error}"))?;

    remote_file
        .flush()
        .map_err(|error| format!("Gagal menyelesaikan penulisan file: {error}"))?;

    Ok(format!("File berhasil diganti: {}", file_path))
}

pub fn add_file(
    config: &ProjectSshConfig,
    file_path: &str,
    content: &str,
) -> Result<String, String> {
    use std::path::{Component, Path};

    // 1. Validasi path.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path.".to_string());
    }

    // 2. Pastikan path menggunakan prefix nama project.
    let project_name = Path::new(&config.root)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid project root.")?;

    let expected_prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&expected_prefix)
        .ok_or("File path must start with project name.")?;

    // 3. Tolak path traversal.
    let path = Path::new(relative_path);

    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("Invalid file path.".to_string());
    }

    // 4. Hubungkan ke server SSH.
    let session = connect(config)?;

    // 5. Inisialisasi SFTP.
    let sftp = session
        .sftp()
        .map_err(|e| format!("Failed to initialize SFTP: {}", e))?;

    let remote_path = Path::new(&config.root).join(relative_path);

    // 6. Periksa apakah file sudah ada.
    if sftp.stat(&remote_path).is_ok() {
        return Err(format!("File sudah ada: {}", file_path));
    }

    // 7. Buat file baru secara eksklusif.
    let mut file = sftp
        .open_mode(
            &remote_path,
            ssh2::OpenFlags::WRITE | ssh2::OpenFlags::CREATE | ssh2::OpenFlags::EXCLUSIVE,
            0o644,
            ssh2::OpenType::File,
        )
        .map_err(|e| format!("Failed to create file: {}", e))?;

    // 8. Tulis konten.
    file.write_all(content.as_bytes())
        .map_err(|e| format!("Failed to write file: {}", e))?;

    file.flush()
        .map_err(|e| format!("Failed to flush file: {}", e))?;

    Ok(format!("File berhasil dibuat: {}", file_path))
}
