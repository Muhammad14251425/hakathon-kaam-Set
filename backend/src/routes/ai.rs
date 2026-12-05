use axum::extract::State;

use crate::{
    ai::{
        intake,
        types::{
            ConfirmBody, ConfirmResponse, IntakeBody, IntakeResponse, PriceTier, PriceTierBody,
        },
    },
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::Json,
    state::AppState,
};

/// One turn of the AI problem-intake chat. Returns a clarifying question or a problem
/// statement with its price tier.
#[utoipa::path(post, path = "/api/v1/ai/intake", tag = "ai", security(("bearer" = [])),
    request_body = IntakeBody,
    responses((status = 200, body = IntakeResponse), (status = 400, body = crate::error::ErrorBody),
              (status = 422, body = crate::error::ErrorBody), (status = 429, body = crate::error::ErrorBody)))]
pub async fn intake(
    State(st): State<AppState>,
    user: AuthUser,
    Json(body): Json<IntakeBody>,
) -> AppResult<axum::Json<IntakeResponse>> {
    Ok(axum::Json(intake::intake(&st, user.id, body).await?))
}

/// Confirm, edit, or dispute the level of the AI's problem statement.
#[utoipa::path(post, path = "/api/v1/ai/confirm", tag = "ai", security(("bearer" = [])),
    request_body = ConfirmBody,
    responses((status = 200, body = ConfirmResponse), (status = 422, body = crate::error::ErrorBody)))]
pub async fn confirm(
    State(st): State<AppState>,
    user: AuthUser,
    Json(body): Json<ConfirmBody>,
) -> AppResult<axum::Json<ConfirmResponse>> {
    Ok(axum::Json(intake::confirm(&st, user.id, body).await?))
}

/// Deterministic price tier for a complexity level (1..4).
#[utoipa::path(post, path = "/api/v1/ai/price-tier", tag = "ai", security(("bearer" = [])),
    request_body = PriceTierBody, responses((status = 200, body = PriceTier)))]
pub async fn price_tier(
    State(st): State<AppState>,
    _user: AuthUser,
    Json(body): Json<PriceTierBody>,
) -> AppResult<axum::Json<PriceTier>> {
    if !(1..=4).contains(&body.complexity_level) {
        return Err(AppError::validation("complexity_level must be 1..4"));
    }
    Ok(axum::Json(st.ai.cfg.price_tier(body.complexity_level)))
}
