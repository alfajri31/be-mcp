use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::oauth_access_token::AccessTokenRecord;
use crate::repositories::oauth_access_token_repository;

const ACCESS_TOKEN_EXPIRES_IN: i64 = 3600;

pub fn generate_access_token() -> String {
    let mut random_bytes = [0u8; 32];

    rand::rng().fill_bytes(&mut random_bytes);

    URL_SAFE_NO_PAD.encode(random_bytes)
}

pub fn hash_access_token(token: &str) -> String {
    let mut hasher = Sha256::new();

    hasher.update(token.as_bytes());

    format!("{:x}", hasher.finalize())
}

pub async fn create_access_token(
    pool: &PgPool,
    user_id: Uuid,
    client_id: &str,
    resource: &str,
    scope: &str,
) -> Result<String, sqlx::Error> {
    let access_token = generate_access_token();

    let token_hash = hash_access_token(&access_token);

    oauth_access_token_repository::create(
        pool,
        &token_hash,
        user_id,
        client_id,
        resource,
        scope,
        ACCESS_TOKEN_EXPIRES_IN,
    )
    .await?;

    Ok(access_token)
}

pub async fn validate_access_token(
    pool: &PgPool,
    raw_token: &str,
) -> Result<Option<AccessTokenRecord>, sqlx::Error> {
    // Hash raw access token menggunakan SHA-256
    let token_hash = format!("{:x}", Sha256::digest(raw_token.as_bytes()));

    // Cari token berdasarkan hash di database
    oauth_access_token_repository::find_by_token_hash(pool, &token_hash).await
}
