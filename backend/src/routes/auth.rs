use axum::{extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    auth::{otp, phone::normalize_pk_mobile, tokens},
    db,
    error::AppResult,
    extract::Json,
    models::{Role, User},
    state::AppState,
};

#[derive(Deserialize, ToSchema)]
pub struct OtpRequest {
    /// `03001234567` or `+923001234567`
    pub phone: String,
}

#[derive(Serialize, ToSchema)]
pub struct OtpSent {
    pub sent: bool,
    pub expires_in: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct OtpVerify {
    pub phone: String,
    pub code: String,
}

#[derive(Serialize, ToSchema)]
pub struct AuthResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user: User,
    pub roles: Vec<Role>,
}

#[derive(Deserialize, ToSchema)]
pub struct RefreshBody {
    pub refresh_token: String,
}

#[derive(Serialize, ToSchema)]
pub struct TokenPairResponse {
    pub access_token: String,
    pub refresh_token: String,
}

/// Send a login code by SMS. Limited to 3 per 10 minutes per phone.
#[utoipa::path(post, path = "/api/v1/auth/otp/request", tag = "auth", request_body = OtpRequest,
    responses((status = 200, body = OtpSent), (status = 422, body = crate::error::ErrorBody), (status = 429, body = crate::error::ErrorBody)))]
pub async fn request_otp(
    State(st): State<AppState>,
    Json(body): Json<OtpRequest>,
) -> AppResult<axum::Json<OtpSent>> {
    let phone = normalize_pk_mobile(&body.phone)?;
    otp::request_code(&st, &phone).await?;
    Ok(axum::Json(OtpSent {
        sent: true,
        expires_in: otp::OTP_TTL_SECS,
    }))
}

/// Verify the code; creates the user on first login.
#[utoipa::path(post, path = "/api/v1/auth/otp/verify", tag = "auth", request_body = OtpVerify,
    responses((status = 200, body = AuthResponse), (status = 401, body = crate::error::ErrorBody)))]
pub async fn verify_otp(
    State(st): State<AppState>,
    Json(body): Json<OtpVerify>,
) -> AppResult<axum::Json<AuthResponse>> {
    let phone = normalize_pk_mobile(&body.phone)?;
    otp::verify_code(&st, &phone, body.code.trim()).await?;
    let user = db::users::upsert_by_phone(&st.db, &phone).await?;
    let roles = db::users::roles(&st.db, user.id).await?;
    let pair = tokens::issue_pair(&st, user.id).await?;
    Ok(axum::Json(AuthResponse {
        access_token: pair.access_token,
        refresh_token: pair.refresh_token,
        user,
        roles,
    }))
}

/// Exchange a refresh token for a new pair (the old refresh token is revoked).
#[utoipa::path(post, path = "/api/v1/auth/refresh", tag = "auth", request_body = RefreshBody,
    responses((status = 200, body = TokenPairResponse), (status = 401, body = crate::error::ErrorBody)))]
pub async fn refresh(
    State(st): State<AppState>,
    Json(body): Json<RefreshBody>,
) -> AppResult<axum::Json<TokenPairResponse>> {
    let pair = tokens::rotate(&st, &body.refresh_token).await?;
    Ok(axum::Json(TokenPairResponse {
        access_token: pair.access_token,
        refresh_token: pair.refresh_token,
    }))
}

/// Revoke a refresh token.
#[utoipa::path(post, path = "/api/v1/auth/logout", tag = "auth", request_body = RefreshBody,
    responses((status = 204)))]
pub async fn logout(
    State(st): State<AppState>,
    Json(body): Json<RefreshBody>,
) -> AppResult<StatusCode> {
    tokens::revoke(&st, &body.refresh_token).await?;
    Ok(StatusCode::NO_CONTENT)
}
