use crate::config::project_ssh::ProjectSshConfig;
use crate::r#enum::remote_os::RemoteOs;
use ssh2::Session;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub fn test_connection(config: &ProjectSshConfig) -> Result<String, String> {
    use std::path::Path;

    // 1. Hubungkan ke SSH.
    let session = connect(config)?;

    // 2. Buka SFTP.
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    // 3. Periksa root project.
    let root = Path::new(&config.root);

    let metadata = sftp
        .stat(root)
        .map_err(|error| format!("Root project tidak ditemukan: {error}"))?;

    // 4. Pastikan root merupakan direktori.
    if !metadata.is_dir() {
        return Err(format!("Root project bukan direktori: {}", config.root));
    }

    // 5. Koneksi berhasil.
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
    use std::io::Read;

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
        use std::path::Path;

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
    use std::path::Path;

    // 1. Hubungkan ke SSH.
    let session = connect(config)?;

    // 2. Buka SFTP.
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    // 3. Ambil informasi root directory.
    let root = Path::new(&config.root);

    let metadata = sftp
        .stat(root)
        .map_err(|error| format!("Root directory tidak ditemukan: {error}"))?;

    // 4. Pastikan root merupakan direktori.
    if !metadata.is_dir() {
        return Err(format!("Path bukan direktori: {}", config.root));
    }

    Ok(format!("Root directory tersedia: {}", config.root))
}

pub fn read_file(config: &ProjectSshConfig, file_path: &str) -> Result<String, String> {
    use std::io::Read;
    use std::path::{Component, Path};

    // 1. Ambil nama project dari root.
    let project_name = Path::new(&config.root)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nama root project tidak valid")?;

    // 2. Validasi input.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }

    // 3. Pastikan path diawali nama project.
    let prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan: {}", prefix))?;

    // 4. Cegah path traversal.
    let relative = Path::new(relative_path);

    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("Invalid file path".to_string());
    }

    // 5. Hubungkan ke SSH.
    let session = connect(config)?;

    // 6. Buka SFTP.
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    // 7. Bentuk remote path.
    let remote_path = Path::new(&config.root).join(relative);

    // 8. Buka file.
    let mut file = sftp
        .open(&remote_path)
        .map_err(|error| format!("Gagal membuka file: {error}"))?;

    // 9. Baca isi file.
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
    use std::io::Write;
    use std::path::{Component, Path};

    // 1. Validasi path.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path".to_string());
    }

    // 2. Pastikan path diawali nama project.
    let project_name = Path::new(&config.root)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Nama root project tidak valid")?;

    let prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("Path harus diawali dengan: {}", prefix))?;

    // 3. Cegah path traversal.
    let relative = Path::new(relative_path);

    if relative
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err("Invalid file path".to_string());
    }

    // 4. Hubungkan ke SSH.
    let session = connect(config)?;

    // 5. Buka SFTP.
    let sftp = session
        .sftp()
        .map_err(|error| format!("Gagal membuka SFTP: {error}"))?;

    // 6. Pastikan file sudah ada.
    let remote_path = Path::new(&config.root).join(relative);

    let metadata = sftp
        .stat(&remote_path)
        .map_err(|error| format!("File tidak ditemukan: {error}"))?;

    if !metadata.is_file() {
        return Err(format!("Path bukan file: {}", file_path));
    }

    // 7. Buka file untuk mengganti isinya.
    let mut file = sftp
        .create(&remote_path)
        .map_err(|error| format!("Gagal membuka file: {error}"))?;

    // 8. Tulis isi baru.
    file.write_all(content.as_bytes())
        .map_err(|error| format!("Gagal menulis file: {error}"))?;

    file.flush()
        .map_err(|error| format!("Gagal menyimpan file: {error}"))?;

    Ok(format!("File berhasil diperbarui: {}", file_path))
}

pub fn add_file(
    config: &ProjectSshConfig,
    file_path: &str,
    content: &str,
) -> Result<String, String> {
    use std::io::Write;
    use std::path::Path;

    // 1. Validasi path.
    if file_path.is_empty() || file_path.starts_with('/') || file_path.contains('\\') {
        return Err("Invalid file path.".to_string());
    }

    // 2. Ambil nama project dari root.
    let root = config.root.trim_end_matches('/');

    let project_name = root
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .ok_or("Invalid project root.")?;

    // 3. Pastikan path menggunakan prefix nama project.
    let expected_prefix = format!("{}/", project_name);

    let relative_path = file_path
        .strip_prefix(&expected_prefix)
        .ok_or("File path must start with project name.")?;

    // 4. Validasi setiap bagian path.
    let segments: Vec<&str> = relative_path.split('/').collect();

    if segments.iter().any(|segment| {
        segment.is_empty() || *segment == "." || *segment == ".." || segment.contains(':')
    }) {
        return Err("Invalid file path.".to_string());
    }

    // 5. Hubungkan ke SSH.
    let session = connect(config)?;

    // 6. Inisialisasi SFTP.
    let sftp = session
        .sftp()
        .map_err(|e| format!("Failed to initialize SFTP: {}", e))?;

    // 7. Bentuk remote path menggunakan separator '/'.
    let remote_path_string = format!("{}/{}", root, relative_path);
    let remote_path = Path::new(&remote_path_string);

    // 8. Buat file secara eksklusif.
    // Jika file sudah ada, operasi ini akan gagal.
    let mut file = sftp
        .open_mode(
            remote_path,
            ssh2::OpenFlags::WRITE | ssh2::OpenFlags::CREATE | ssh2::OpenFlags::EXCLUSIVE,
            0o644,
            ssh2::OpenType::File,
        )
        .map_err(|e| format!("Failed to create file: {}", e))?;

    // 9. Tulis konten.
    file.write_all(content.as_bytes())
        .map_err(|e| format!("Failed to write file: {}", e))?;

    file.flush()
        .map_err(|e| format!("Failed to flush file: {}", e))?;

    Ok(format!("File berhasil dibuat: {}", file_path))
}

pub fn detect_remote_os(config: &ProjectSshConfig) -> Result<RemoteOs, String> {
    use std::io::Read;

    let session = connect(config)?;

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

        if channel.exit_status().unwrap_or(-1) == 0 {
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

        if channel.exit_status().unwrap_or(-1) == 0 && output.contains("Windows") {
            return Ok(RemoteOs::Windows);
        }
    }

    Ok(RemoteOs::Unknown)
}
