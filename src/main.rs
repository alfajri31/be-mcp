mod app_state;
mod config;
mod controllers;
mod dto;
mod r#enum;
mod errors;
mod middleware;
mod models;
mod repositories;
mod routes;
mod services;

use std::env;
use std::sync::Arc;

use tokio::net::TcpListener;

use crate::app_state::AppState;
use crate::services::project_session_service::ProjectSessionStore;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().expect("File .env tidak ditemukan atau gagal dibaca");

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL belum dikonfigurasi");

    let pool = config::database::create_pool(&database_url)
        .await
        .expect("Gagal terhubung ke PostgreSQL");

    println!("PostgreSQL terhubung");

    if let Err(error) = sqlx::migrate!("./migrations").run(&pool).await {
        eprintln!("Database migration gagal: {error}");
        return;
    }

    let owner_username = env::var("OWNER_USERNAME").expect("OWNER_USERNAME belum dikonfigurasi");
    let owner_password = env::var("OWNER_PASSWORD").expect("OWNER_PASSWORD belum dikonfigurasi");

    services::owner_service::ensure_owner(&pool, &owner_username, &owner_password)
        .await
        .expect("Gagal memastikan owner account tersedia");

    let project_registry = config::project_ssh::ProjectRegistry::load_from_env()
        .expect("Gagal membaca konfigurasi SSH");

    for (project_name, ssh_config) in &project_registry.projects {
        println!("Memeriksa koneksi SSH project: {project_name}");

        let ssh_config = ssh_config.clone();

        let result = tokio::task::spawn_blocking(move || {
            let session = services::ssh_service::connect(&ssh_config)?;

            if !session.authenticated() {
                return Err("SSH belum terautentikasi".to_string());
            }

            services::ssh_service::check_project_root(&ssh_config)
        })
        .await;

        match result {
            Ok(Ok(message)) => {
                println!("SSH CONNECTION: CONNECTED");
                println!("ROOT CHECK: {message}");
            }
            Ok(Err(error)) => {
                eprintln!("SSH CONNECTION / ROOT CHECK FAILED: {error}");
            }
            Err(error) => {
                eprintln!("SSH TASK FAILED: {error}");
            }
        }
    }

    let server_port: u16 = env::var("SERVER_PORT")
        .expect("SERVER_PORT belum dikonfigurasi")
        .parse()
        .expect("SERVER_PORT harus berupa angka");

    let listener = TcpListener::bind(("127.0.0.1", server_port))
        .await
        .expect("Gagal melakukan bind ke port server");

    let app_state = AppState {
        pool,
        project_registry: Arc::new(project_registry),
        project_sessions: ProjectSessionStore::default(),
    };

    let app = routes::app_routes(app_state);

    println!("be-mcp is running on port {server_port}");

    axum::serve(listener, app)
        .await
        .expect("Server gagal dijalankan");
}
