use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;

/// Every API error, rendered as `{ "error": { "code": "...", "message": "..." } }`.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    /// Bad file / media (400 with code VALIDATION, per the AI intake contract).
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    InvalidPhone(String),
    #[error("{0}")]
    RateLimited(String),
    #[error("{0}")]
    InvalidOtp(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    InvalidState(String),
    #[error("{0}")]
    Conflict(String),
    #[error("wrong start code")]
    InvalidStartCode { attempts_left: i32 },
    #[error("{0}")]
    Locked(String),
    #[error("{0}")]
    OtpSendFailed(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Error body, for OpenAPI docs.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorDetail {
    /// Machine readable code, e.g. `INVALID_STATE`.
    pub code: String,
    pub message: String,
    /// Only for `INVALID_START_CODE`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempts_left: Option<i32>,
}

impl AppError {
    pub fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            AppError::Validation(_) => (StatusCode::UNPROCESSABLE_ENTITY, "VALIDATION"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "VALIDATION"),
            AppError::InvalidPhone(_) => (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_PHONE"),
            AppError::RateLimited(_) => (StatusCode::TOO_MANY_REQUESTS, "RATE_LIMITED"),
            AppError::InvalidOtp(_) => (StatusCode::UNAUTHORIZED, "INVALID_OTP"),
            AppError::Unauthorized(_) => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
            AppError::Forbidden(_) => (StatusCode::FORBIDDEN, "FORBIDDEN"),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            AppError::InvalidState(_) => (StatusCode::CONFLICT, "INVALID_STATE"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "CONFLICT"),
            AppError::InvalidStartCode { .. } => {
                (StatusCode::UNPROCESSABLE_ENTITY, "INVALID_START_CODE")
            }
            AppError::Locked(_) => (StatusCode::LOCKED, "LOCKED"),
            AppError::OtpSendFailed(_) => (StatusCode::BAD_GATEWAY, "OTP_SEND_FAILED"),
            AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL"),
        }
    }

    pub fn validation(msg: impl Into<String>) -> Self {
        AppError::Validation(msg.into())
    }
    pub fn not_found(what: &str) -> Self {
        AppError::NotFound(format!("{what} not found"))
    }
    pub fn invalid_state(msg: impl Into<String>) -> Self {
        AppError::InvalidState(msg.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code) = self.status_and_code();
        let message = match &self {
            AppError::Internal(e) => {
                tracing::error!(error = ?e, "internal error");
                "Something went wrong".to_string()
            }
            other => other.to_string(),
        };
        let mut detail = json!({ "code": code, "message": message });
        if let AppError::InvalidStartCode { attempts_left } = &self {
            detail["attempts_left"] = json!(attempts_left);
        }
        (status, Json(json!({ "error": detail }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => AppError::NotFound("not found".into()),
            other => AppError::Internal(other.into()),
        }
    }
}

impl From<redis::RedisError> for AppError {
    fn from(e: redis::RedisError) -> Self {
        AppError::Internal(e.into())
    }
}

impl From<validator::ValidationErrors> for AppError {
    fn from(e: validator::ValidationErrors) -> Self {
        AppError::Validation(e.to_string().replace('\n', "; "))
    }
}

pub type AppResult<T> = Result<T, AppError>;
