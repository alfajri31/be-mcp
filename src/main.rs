mod config;
mod controllers;
mod dto;
mod errors;
mod middleware;
mod models;
mod repositories;
mod routes;
mod services;

use std::env;
use tokio::net::TcpListener;

use crate::services::ssh_service;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().expect("File .env tidak ditemukan atau gagal dibaca");

    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL belum dikonfigurasi");

    let pool = config::database::create_pool(&database_url)
        .await
        .expect("Gagal terhubung ke postgreSQL");

    println!("PostgreSQL terhubung");

    let migrate = sqlx::migrate!("./migrations").run(&pool).await;

    if let Err(error) = migrate {
        println!("{error:?}");
    }

    let listener = TcpListener::bind("127.0.0.1:4719")
        .await
        .expect("Failed to bind port");

    let owner_username = env::var("OWNER_USERNAME").expect("OWNER_USERNAME belum dikonfigurasi");

    let owner_password = env::var("OWNER_PASSWORD").expect("OWNER_PASSWORD belum dikonfigurasi");

    services::owner_service::ensure_owner(&pool, &owner_username, &owner_password).await;

    let ssh_config = config::project_ssh::ProjectSshConfig::load_be_mcp()
        .expect("Gagal membaca konfigurasi SSH");

    println!("SSH Host: {}", ssh_config.host);
    println!("SSH Port: {}", ssh_config.port);
    println!("SSH User: {}", ssh_config.username);
    println!("SSH Root: {}", ssh_config.root);

    // match services::ssh_service::test_connection(&ssh_config) {
    //     Ok(message) => println!("{message}"),
    //     Err(error) => println!("SSH ERROR: {error}"),
    // }

    match services::ssh_service::connect(&ssh_config) {
        Ok(session) => println!("SSH berhasil terhubung: {}", session.authenticated()),
        Err(error) => println!("SSH ERROR: {error}"),
    }

    let app = routes::app_routes(pool.clone());

    println!("be-mcp running at http://localhost:4719");

    axum::serve(listener, app).await.expect("Server failed");
}
