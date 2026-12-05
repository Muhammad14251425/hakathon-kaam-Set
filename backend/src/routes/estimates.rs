use axum::extract::State;
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::Json,
    services::{
        estimate::{Estimate, EstimateInput},
        storage::{key_belongs_to, UploadKind},
    },
    state::AppState,
};

#[derive(Deserialize, ToSchema)]
pub struct EstimateBody {
    pub trade_hint: Option<String>,
    pub text: Option<String>,
    pub voice_key: Option<String>,
    #[serde(default)]
    pub media_keys: Vec<String>,
}

/// AI estimate for a problem (mocked in MVP1).
#[utoipa::path(post, path = "/api/v1/estimates", tag = "requests", security(("bearer" = [])),
    request_body = EstimateBody, responses((status = 200, body = Estimate)))]
pub async fn create(
    State(st): State<AppState>,
    user: AuthUser,
    Json(b): Json<EstimateBody>,
) -> AppResult<axum::Json<Estimate>> {
    if let Some(k) = &b.voice_key {
        if !key_belongs_to(k, user.id, &[UploadKind::Voice]) {
            return Err(AppError::validation("voice_key is not yours"));
        }
    }
    if b.media_keys.len() > 5
        || b.media_keys
            .iter()
            .any(|k| !key_belongs_to(k, user.id, &[UploadKind::Image, UploadKind::Video]))
    {
        return Err(AppError::validation("invalid media_keys"));
    }
    let input = EstimateInput {
        trade_hint: b.trade_hint.filter(|s| !s.trim().is_empty()),
        text: b.text,
        voice_url: st.storage.presign_get_opt(b.voice_key.as_deref()).await?,
        media_urls: st.storage.presign_get_all(&b.media_keys).await?,
    };
    let estimate = st
        .estimator
        .estimate(input)
        .await
        .map_err(|e| AppError::Internal(e.into()))?;
    Ok(axum::Json(estimate))
}
