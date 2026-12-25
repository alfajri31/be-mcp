use sqlx::PgPool;
use uuid::Uuid;

use crate::models::oauth_authorization_code::AuthorizationCodeRecord;

pub async fn ceate(
    pool: &PgPool,
    code_hash: &str,
    client_id: &str,
    user_id: uuid::Uuid,
    redirect_uri: &str,
    code_challenge: &str,
    resource: &str,
    scope: &str,
) -> Result<(), sqlx::Error> {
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
        VALUES ($1, $2, $3, $4, $5, 'S256', $6, $7,
                NOW() + INTERVAL '5 minutes')
        "#,
    )
    .bind(code_hash)
    .bind(client_id)
    .bind(user_id)
    .bind(redirect_uri)
    .bind(code_challenge)
    .bind(resource)
    .bind(scope)
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn find_by_code_hash(
    pool: &PgPool,
    code_hash: &str,
) -> Result<Option<AuthorizationCodeRecord>, sqlx::Error> {
    let record = sqlx::query_as::<_, AuthorizationCodeRecord>(
        r#"
    SELECT
        id,
        client_id,
        user_id,
        redirect_uri,
        code_challenge,
        code_challenge_method,
        resource,
        scope,
        expires_at,
        used_at
    FROM oauth_authorization_codes
    WHERE code_hash = $1
    "#,
    )
    .bind(code_hash)
    .fetch_optional(pool)
    .await?;

    Ok(record)
}

pub async fn consume(
    pool: &PgPool,
    code_hash: &str,
    client_id: &str,
    redirect_uri: &str,
    resource: &str,
) -> Result<Option<AuthorizationCodeRecord>, sqlx::Error> {
    let record = sqlx::query_as::<_, AuthorizationCodeRecord>(
        r#"
        UPDATE oauth_authorization_codes
        SET used_at = NOW()
        WHERE code_hash = $1
          AND client_id = $2
          AND redirect_uri = $3
          AND resource = $4
          AND expires_at > NOW()
          AND used_at IS NULL
        RETURNING
            id,
            client_id,
            user_id,
            redirect_uri,
            code_challenge,
            code_challenge_method,
            resource,
            scope,
            expires_at,
            used_at
        "#,
    )
    .bind(code_hash)
    .bind(client_id)
    .bind(redirect_uri)
    .bind(resource)
    .fetch_optional(pool)
    .await?;

    Ok(record)
}

pub async fn consume_and_create_access_token(
    pool: &PgPool,
    code_hash: &str,
    client_id: &str,
    redirect_uri: &str,
    resource: &str,
    token_hash: &str,
    user_id: Uuid,
    scope: &str,
    expires_in_seconds: i64, //i64 => integer
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let consumed = sqlx::query(
        r#"
        UPDATE oauth_authorization_codes
        SET used_at = NOW()
        WHERE code_hash = $1
          AND client_id = $2
          AND redirect_uri = $3
          AND resource = $4
          AND user_id = $5
          AND expires_at > NOW()
          AND used_at IS NULL
        "#,
    )
    .bind(code_hash)
    .bind(client_id)
    .bind(redirect_uri)
    .bind(resource)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    if consumed.rows_affected() != 1 {
        tx.rollback().await?;
        return Ok(false);
    }

    sqlx::query(
        r#"
        INSERT INTO oauth_access_tokens (
            token_hash,
            user_id,
            client_id,
            resource,
            scope,
            expires_at
        )
        VALUES (
            $1, $2, $3, $4, $5,
            NOW() + ($6 * INTERVAL '1 second')
        )
        "#,
    )
    .bind(token_hash)
    .bind(user_id)
    .bind(client_id)
    .bind(resource)
    .bind(scope)
    .bind(expires_in_seconds)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(true)
}
