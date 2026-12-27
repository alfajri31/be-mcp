use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::models::oauth_authorization_code::AuthorizationCodeRecord;
use crate::repositories::oauth_authorization_code_repository;
use crate::services::oauth_access_token_service::{generate_access_token, hash_access_token};

const ACCESS_TOKEN_EXPIRES_IN_SECONDS: i64 = 3600;

pub fn generate_authorization_code() -> String {
    let mut random_bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut random_bytes);

    URL_SAFE_NO_PAD.encode(random_bytes)
}

pub fn hash_authorization_code(code: &str) -> String {
    let digest = Sha256::digest(code.as_bytes());
    format!("{digest:x}")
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
    let code = generate_authorization_code();
    let code_hash = hash_authorization_code(&code);

    oauth_authorization_code_repository::create(
        pool,
        &code_hash,
        client_id,
        user_id,
        redirect_uri,
        code_challenge,
        resource,
        scope,
    )
    .await?;

    Ok(code)
}

pub async fn find_authorization_code(
    pool: &PgPool,
    code: &str,
) -> Result<Option<AuthorizationCodeRecord>, sqlx::Error> {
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
        ACCESS_TOKEN_EXPIRES_IN_SECONDS,
    )
    .await?;

    if !consumed {
        return Ok(None);
    }

    Ok(Some((access_token, record.scope)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_code_has_expected_entropy_length() {
        let code = generate_authorization_code();
        let decoded = URL_SAFE_NO_PAD.decode(code).unwrap();

        assert_eq!(decoded.len(), 32);
    }

    #[test]
    fn authorization_code_hash_is_stable() {
        assert_eq!(
            hash_authorization_code("sample-code"),
            hash_authorization_code("sample-code")
        );
    }
}
