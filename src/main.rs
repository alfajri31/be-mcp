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
        .expect("Gagal terhubung ke postgreSQL");

    println!("PostgreSQL terhubung");

    let migrate = sqlx::migrate!("./migrations").run(&pool).await;

    if let Err(error) = migrate {
        println!("{error:?}");
    }

    let server_port: u16 = env::var("SERVER_PORT")
        .expect("SERVER_PORT belum dikonfigurasi")
        .parse()
        .expect("SERVER_PORT harus berupa angka");

    let listener = TcpListener::bind(("127.0.0.1", server_port))
        .await
        .expect("Failed to bind port");

    let owner_username = env::var("OWNER_USERNAME").expect("OWNER_USERNAME belum dikonfigurasi");

    let owner_password = env::var("OWNER_PASSWORD").expect("OWNER_PASSWORD belum dikonfigurasi");

    services::owner_service::ensure_owner(&pool, &owner_username, &owner_password).await;

    let project_registry = config::project_ssh::ProjectRegistry::load_from_env()
        .expect("Gagal membaca konfigurasi SSH");

    println!("Project SSH berhasil dimuat:");

    for (project_name, ssh_config) in &project_registry.projects {
        println!("\nProject: {}", project_name);

        let ssh_config = ssh_config.clone();

        // move artinya memindahkan value dari luar scope ke dalam scope, bermanfaat ketika proses lain menggunakan variabel yang sama
        // move , kemudian tanda ini || { ... } → mendefinisikan pekerjaan.
        // ketika rust mendeteksi variable yang dimaksud sudah di move, maka value nya akan hilang karena sudah dipindahkan ke scope yang dimaksud
        let result = tokio::task::spawn_blocking(move || {
            // 1. Connect SSH
            let session = services::ssh_service::connect(&ssh_config)?;

            if !session.authenticated() {
                return Err("SSH belum terautentikasi".to_string());
            }

            // 2. Check project root
            let root_result = services::ssh_service::check_project_root(&ssh_config)?;

            Ok(root_result)
        })
        .await;

        match result {
            Ok(Ok(message)) => {
                println!("SSH CONNECTION: CONNECTED");
                println!("ROOT CHECK: {}", message);
            }
            Ok(Err(error)) => {
                println!("SSH CONNECTION / ROOT CHECK FAILED: {}", error);
            }
            Err(error) => {
                println!("SSH TASK FAILED: {}", error);
            }
        }
    }

    // match services::ssh_service::test_connection(&ssh_config) {
    //     Ok(message) => println!("{message}"),
    //     Err(error) => println!("SSH ERROR: {error}"),
    // }

    //test ssh
    // match services::ssh_service::connect(&ssh_config) {
    //     Ok(session) => println!("SSH berhasil terhubung: {}", session.authenticated()),
    //     Err(error) => println!("SSH ERROR: {error}"),
    // }

    // match services::ssh_service::execute_command(&ssh_config, "pwd && ls -la") {
    //     Ok(output) => {
    //         println!("COMMAND SUCCESS:");
    //         println!("{output}");
    //     }
    //     Err(error) => {
    //         println!("COMMAND ERROR: {error}");
    //     }
    // }

    // match services::ssh_service::read_project_structure(&ssh_config) {
    //     Ok(output) => {
    //         println!("PROJECT STRUCTURE:");
    //         println!("{output}");
    //     }
    //     Err(error) => {
    //         println!("ERROR: {error}");
    //     }
    // }
    //end test ssh

    let app_state = AppState {
        pool: pool.clone(),
        project_registry: Arc::new(project_registry),
        project_sessions: ProjectSessionStore::default(),
    };

    let app = routes::app_routes(app_state);

    println!("\nbe-mcp has running");

    axum::serve(listener, app).await.expect("Server failed");
}
