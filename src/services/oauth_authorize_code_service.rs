use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    models::oauth_authorization_code::{self, AuthorizationCodeRecord},
    repositories::oauth_authorization_code_repository,
};

use crate::services::oauth_access_token_service::{generate_access_token, hash_access_token};

pub fn generate_authorization_code() -> String {
    //menyediakan buffer sebesar 32 bytes
    let mut random_bytes = [0u8, 32];

    //mengisi buffer menggunakan crypthographically secure RNG
    rand::rng().fill_bytes(&mut random_bytes);

    //mengubah random bytes menjadi base64 url-safe tanpa padding
    URL_SAFE_NO_PAD.encode(random_bytes)
}

pub fn hash_authorization_code(code: &str) -> String {
    let mut hasher = Sha256::new();

    hasher.update(code.as_bytes());

    let result = hasher.finalize();

    format!("{:x}", result)
}

pub async fn create_authorization_code(
    pool: &PgPool,
    client_id: &str,
    user_id: Uuid,
    redirect_uri: &str,
    code_challenge: &str,
    resource: &str,
    scope: &str,
) -> Result<String, sqlx::Error> {
    // 1. Generate authorization code asli.
    let code = generate_authorization_code();

    // 2. Hash authorization code.
    let code_hash = hash_authorization_code(&code);

    // 3. Simpan hash dan metadata ke PostgreSQL.
    sqlx::query(
        r#"
        INSERT INTO oauth_authorization_codes (
            code_hash,
            client_id,
            user_id,
            redirect_uri,
            code_challenge,
            code_challenge_method,
            resource,
            scope,
            expires_at
        )
        VALUES (
            $1,
            $2,
            $3::uuid,
            $4,
            $5,
            'S256',
            $6,
            $7,
            NOW() + INTERVAL '5 minutes'
        )
        "#,
    )
    .bind(&code_hash)
    .bind(client_id)
    .bind(user_id)
    .bind(redirect_uri)
    .bind(code_challenge)
    .bind(resource)
    .bind(scope)
    .execute(pool)
    .await?;

    // 4. Kembalikan code asli kepada pemanggil.
    Ok(code)
}

// pub async fn validate_authorization_code(
//     pool: &PgPool,
//     code: &str
// ) -> Result<bool,sqlx::Error> {

//     let code hash = hash_authorization_code(code);

//     let record = oauth_authorization_code_repository::find_by_code(pool, &code_hash).await?;

//     return Null
// }

pub async fn find_authorization_cde(
    pool: &PgPool,
    code: &str,
) -> Result<Option<crate::models::oauth_authorization_code::AuthorizationCodeRecord>, sqlx::Error> {
    let code_hash = hash_authorization_code(code);

    oauth_authorization_code_repository::find_by_code_hash(pool, &code_hash).await
}

pub async fn validate_authorization_code(
    pool: &PgPool,
    code: &str,
    client_id: &str,
    redirect_uri: &str,
    resource: &str,
    code_verifier: &str,
) -> Result<Option<AuthorizationCodeRecord>, sqlx::Error> {
    let code_hash = hash_authorization_code(code);

    let Some(record) =
        oauth_authorization_code_repository::find_by_code_hash(pool, &code_hash).await?
    else {
        return Ok(None);
    };

    if record.code_challenge_method != "S256" {
        return Ok(None);
    }

    let calculated_challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    if calculated_challenge != record.code_challenge {
        return Ok(None);
    }

    oauth_authorization_code_repository::consume(
        pool,
        &code_hash,
        client_id,
        redirect_uri,
        resource,
    )
    .await
}

pub async fn exchange_authorization_code(
    pool: &PgPool,
    code: &str,
    client_id: &str,
    redirect_uri: &str,
    resource: &str,
    code_verifier: &str,
) -> Result<Option<(String, String)>, sqlx::Error> {
    let code_hash = hash_authorization_code(code);

    let Some(record) =
        oauth_authorization_code_repository::find_by_code_hash(pool, &code_hash).await?
    else {
        return Ok(None);
    };

    if record.code_challenge_method != "S256" {
        return Ok(None);
    }

    let calculated_challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier.as_bytes()));

    if calculated_challenge != record.code_challenge {
        return Ok(None);
    }

    let access_token = generate_access_token();
    let token_hash = hash_access_token(&access_token);

    let consumed = oauth_authorization_code_repository::consume_and_create_access_token(
        pool,
        &code_hash,
        client_id,
        redirect_uri,
        resource,
        &token_hash,
        record.user_id,
        &record.scope,
        3600,
    )
    .await?;

    if !consumed {
        return Ok(None);
    }

    Ok(Some((access_token, record.scope)))
}
