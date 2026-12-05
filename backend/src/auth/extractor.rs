use axum::{extract::FromRequestParts, http::request::Parts};
use uuid::Uuid;

use crate::{auth::jwt, error::AppError, state::AppState};

/// Any authenticated user (`Authorization: Bearer <access token>`).
#[derive(Clone, Copy, Debug)]
pub struct AuthUser {
    pub id: Uuid,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("missing bearer token".into()))?;
        let token = header
            .strip_prefix("Bearer ")
            .or_else(|| header.strip_prefix("bearer "))
            .ok_or_else(|| AppError::Unauthorized("missing bearer token".into()))?;
        let id = jwt::verify_access(&st.cfg, token.trim())?;
        Ok(AuthUser { id })
    }
}

/// An authenticated user who has a worker profile.
#[derive(Clone, Copy, Debug)]
pub struct WorkerUser {
    pub id: Uuid,
}

impl FromRequestParts<AppState> for WorkerUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, st).await?;
        let exists = sqlx::query_scalar!(
            r#"select exists(select 1 from worker_profiles where user_id = $1) as "e!""#,
            user.id
        )
        .fetch_one(&st.db)
        .await?;
        if !exists {
            return Err(AppError::Forbidden("create a worker profile first".into()));
        }
        Ok(WorkerUser { id: user.id })
    }
}
