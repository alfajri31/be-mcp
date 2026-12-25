use crate::config::project_ssh::ProjectSshConfig;
use ssh2::Session;
use std::io::Read;
use std::net::TcpStream;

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
    let tcp = TcpStream::connect((config.host.as_str(), config.port))
        .map_err(|error| format!("Gagal menghubungi SSH: {error}"))?;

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

pub fn execute_command(
    config: &ProjectSshConfig,
    command: &str,
) -> Result<String, String> {
    // Membuat koneksi SSH
    let session = connect(config)?;

    // Membuka SSH channel
    let mut channel = session.channel_session()
        .map_err(|error| format!("Gagal membuka SSH channel: {error}"))?;

    // Menjalankan command
    channel.exec(command)
        .map_err(|error| format!("Gagal menjalankan command: {error}"))?;

    // Membaca output
    let mut output = String::new();

    channel.read_to_string(&mut output)
        .map_err(|error| format!("Gagal membaca output: {error}"))?;

    // Menunggu command selesai
    channel.wait_close()
        .map_err(|error| format!("Gagal menutup channel: {error}"))?;

    // Memeriksa exit status
    let exit_status = channel.exit_status()
        .map_err(|error| format!("Gagal membaca exit status: {error}"))?;

    if exit_status != 0 {
        return Err(format!(
            "Command gagal dengan exit status {exit_status}: {output}"
        ));
    }

    Ok(output)
}