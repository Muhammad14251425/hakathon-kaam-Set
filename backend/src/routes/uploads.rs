use axum::extract::State;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    auth::AuthUser,
    error::{AppError, AppResult},
    extract::Json,
    services::storage::{new_key, UploadKind},
    state::AppState,
};

#[derive(Deserialize, ToSchema)]
pub struct PresignBody {
    pub kind: UploadKind,
    /// e.g. `audio/m4a`, `image/jpeg`, `video/mp4`
    pub content_type: String,
}

#[derive(Serialize, ToSchema)]
pub struct PresignResponse {
    /// Pass this key back in `voice_key` / `media_keys`.
    pub key: String,
    /// `PUT` the file here with the same `Content-Type` header.
    pub upload_url: String,
    pub expires_in: u64,
}

/// Get a presigned PUT URL for a voice note, photo or video.
#[utoipa::path(post, path = "/api/v1/uploads/presign", tag = "uploads", security(("bearer" = [])),
    request_body = PresignBody, responses((status = 200, body = PresignResponse)))]
pub async fn presign(
    State(st): State<AppState>,
    user: AuthUser,
    Json(b): Json<PresignBody>,
) -> AppResult<axum::Json<PresignResponse>> {
    let ext = b
        .kind
        .extension(&b.content_type)
        .ok_or_else(|| AppError::validation("content_type not allowed for this kind"))?;
    let key = new_key(b.kind, user.id, ext);
    let upload_url = st.storage.presign_put(&key, b.content_type.trim()).await?;
    Ok(axum::Json(PresignResponse {
        key,
        upload_url,
        expires_in: st.storage.ttl_secs(),
    }))
}
