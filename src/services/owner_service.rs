use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};

use sqlx::PgPool;

use crate::dto::request::oauth_authorize_request::OAuthAuthorizeRequest;

// Membuat password hash
pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes())?
        .to_string();

    Ok(password_hash)
}

// Memeriksa password dengan hash dari database
pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    let parsed_hash = match PasswordHash::new(stored_hash) {
        Ok(hash) => hash,
        Err(_) => return false,
    };

    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

// Memastikan owner account tersedia
pub async fn ensure_owner(
    pool: &PgPool,
    username: &str,
    password: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE username = $1)")
        .bind(username)
        .fetch_one(pool)
        .await?;

    if exists {
        println!("Owner account already exists");
        return Ok(());
    }

    let password_hash = hash_password(password)?;

    sqlx::query("INSERT INTO users (username, password_hash) VALUES ($1, $2)")
        .bind(username)
        .bind(password_hash)
        .execute(pool)
        .await?;

    println!("Owner account created successfully");

    Ok(())
}

pub async fn verify_owner_credentials(
    pool: &PgPool,
    username: &str,
    password: &str,
) -> Result<bool, sqlx::Error> {
    let stored_hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE username = $1")
            .bind(username)
            .fetch_optional(pool)
            .await?;

    let Some(stored_hash) = stored_hash else {
        return Ok(false);
    };

    Ok(verify_password(password, &stored_hash))

    // Ok(true)   // Mengembalikan nilai Result<bool, Error>
    // Ok(true);  // Mengeksekusi ekspresi, lalu membuang hasilnya
}

pub fn validate_authorize_request(
    request: &OAuthAuthorizeRequest,
    issuer: &str,
    expected_resource: &str,
) -> Result<(), String> {
    if request.response_type != "code" {
        return Err("Unsupported response_type".to_string());
    }

    if request.client_id.trim().is_empty() {
        return Err("client_id is required".to_string());
    }

    if request.redirect_uri.trim().is_empty() {
        return Err("redirect_uri is required".to_string());
    }

    if request.state.trim().is_empty() {
        return Err("state is required".to_string());
    }

    if request.code_challenge.trim().is_empty() {
        return Err("code_challenge is required".to_string());
    }

    if request.code_challenge_method != "S256" {
        return Err("Only S256 is supported".to_string());
    }

    if request.resource != expected_resource {
        return Err("Invalid resource".to_string());
    }

    if request.scope != "mcp:tools" {
        return Err("Unsupported scope".to_string());
    }

    let _ = issuer;

    Ok(())
}

pub async fn find_owner_id(
    pool: &PgPool,
    username: &str,
) -> Result<Option<uuid::Uuid>, sqlx::Error> {
    let user_id = sqlx::query_scalar::<_, uuid::Uuid>("SELECT id FROM users WHERE username = $1")
        .bind(username)
        .fetch_optional(pool)
        .await?;

    Ok(user_id)
}

// Unit testing
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_verification() {
        let password = "MySecurePassword123!";

        let hash = hash_password(password).unwrap();

        assert!(verify_password(password, &hash));

        assert!(!verify_password("WrongPassword123!", &hash));
    }
}
