//! Refresh tokens: `"{id}.{secret}"`, only the SHA-256 of the secret is stored.

use chrono::{Duration, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{auth::jwt, error::AppError, state::AppState};

pub struct TokenPair {
    pub access_token: String,
    pub refresh_token: String,
}

fn hash_secret(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

fn parse(token: &str) -> Option<(Uuid, &str)> {
    let (id, secret) = token.split_once('.')?;
    Some((Uuid::parse_str(id).ok()?, secret))
}

/// Issue a new access + refresh token pair for a user.
pub async fn issue_pair(st: &AppState, user_id: Uuid) -> Result<TokenPair, AppError> {
    let access_token = jwt::issue_access(&st.cfg, user_id)?;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let secret = hex::encode(bytes);
    let id = Uuid::now_v7();
    let expires_at = Utc::now() + Duration::days(st.cfg.refresh_token_ttl_days);
    sqlx::query!(
        "insert into refresh_tokens (id, user_id, token_hash, expires_at) values ($1, $2, $3, $4)",
        id,
        user_id,
        hash_secret(&secret),
        expires_at
    )
    .execute(&st.db)
    .await?;
    Ok(TokenPair {
        access_token,
        refresh_token: format!("{id}.{secret}"),
    })
}

/// Rotate a refresh token: revoke the old one and issue a new pair.
pub async fn rotate(st: &AppState, token: &str) -> Result<TokenPair, AppError> {
    let invalid = || AppError::Unauthorized("invalid refresh token".into());
    let (id, secret) = parse(token).ok_or_else(invalid)?;
    let user_id = sqlx::query_scalar!(
        "update refresh_tokens set revoked_at = now()
         where id = $1 and token_hash = $2 and revoked_at is null and expires_at > now()
         returning user_id",
        id,
        hash_secret(secret)
    )
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(invalid)?;
    issue_pair(st, user_id).await
}

/// Revoke a refresh token (logout). Unknown tokens are ignored.
pub async fn revoke(st: &AppState, token: &str) -> Result<(), AppError> {
    if let Some((id, secret)) = parse(token) {
        sqlx::query!(
            "update refresh_tokens set revoked_at = now()
             where id = $1 and token_hash = $2 and revoked_at is null",
            id,
            hash_secret(secret)
        )
        .execute(&st.db)
        .await?;
    }
    Ok(())
}
