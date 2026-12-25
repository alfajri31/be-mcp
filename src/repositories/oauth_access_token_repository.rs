use sqlx::PgPool;
use uuid::Uuid;

use crate::models::oauth_access_token::AccessTokenRecord;

pub async fn create(
    pool: &PgPool,
    token_hash: &str,
    user_id: Uuid,
    client_id: &str,
    resource: &str,
    scope: &str,
    expires_in_seconds: i64,
) -> Result<(), sqlx::Error> {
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
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn find_by_token_hash(
    pool: &PgPool,
    token_hash: &str,
) -> Result<Option<AccessTokenRecord>, sqlx::Error> {
    let record = sqlx::query_as::<_, AccessTokenRecord>(
        r#"
        SELECT
            id,
            user_id,
            client_id,
            resource,
            scope,
            expires_at,
            revoked_at
        FROM oauth_access_tokens
        WHERE token_hash = $1
          AND expires_at > NOW()
          AND revoked_at IS NULL
        "#,
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;

    Ok(record)
}
