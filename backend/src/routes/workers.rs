use axum::extract::State;
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    db,
    error::{AppError, AppResult},
    extract::Path,
    models::WorkerPublic,
    state::AppState,
};

/// A worker's public profile.
#[utoipa::path(get, path = "/api/v1/workers/{id}", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = WorkerPublic), (status = 404, body = crate::error::ErrorBody)))]
pub async fn public_profile(
    State(st): State<AppState>,
    _user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<WorkerPublic>> {
    db::users::worker_public(&st.db, id)
        .await?
        .map(axum::Json)
        .ok_or_else(|| AppError::not_found("worker"))
}
