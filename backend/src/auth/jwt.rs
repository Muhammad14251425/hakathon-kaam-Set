use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{config::Config, error::AppError};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub iat: i64,
    pub exp: i64,
    pub typ: String,
}

/// Issue a short-lived access token.
pub fn issue_access(cfg: &Config, user_id: Uuid) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: user_id,
        iat: now,
        exp: now + cfg.access_token_ttl_secs,
        typ: "access".into(),
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(cfg.jwt_secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(e.into()))
}

/// Verify an access token and return the user id.
pub fn verify_access(cfg: &Config, token: &str) -> Result<Uuid, AppError> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 5;
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(cfg.jwt_secret.as_bytes()),
        &validation,
    )
    .map_err(|_| AppError::Unauthorized("invalid or expired token".into()))?;
    if data.claims.typ != "access" {
        return Err(AppError::Unauthorized("wrong token type".into()));
    }
    Ok(data.claims.sub)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let cfg = Config::for_tests("postgres://x".into());
        let id = Uuid::now_v7();
        let token = issue_access(&cfg, id).expect("issue");
        assert_eq!(verify_access(&cfg, &token).expect("verify"), id);
        let mut other = cfg.clone();
        other.jwt_secret = "another-secret-another-secret".into();
        assert!(verify_access(&other, &token).is_err());
    }

    #[test]
    fn expired_token_rejected() {
        let mut cfg = Config::for_tests("postgres://x".into());
        cfg.access_token_ttl_secs = -60;
        let token = issue_access(&cfg, Uuid::now_v7()).expect("issue");
        assert!(verify_access(&cfg, &token).is_err());
    }
}
