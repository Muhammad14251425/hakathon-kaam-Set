use axum::{extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use validator::Validate;

use crate::{
    auth::AuthUser,
    db,
    error::{AppError, AppResult},
    extract::Json,
    models::{Role, User, WorkerProfile},
    state::AppState,
};

#[derive(Serialize, ToSchema)]
pub struct MeResponse {
    pub user: User,
    pub roles: Vec<Role>,
    pub worker_profile: Option<WorkerProfile>,
}

#[derive(Deserialize, Validate, ToSchema)]
pub struct UpdateMe {
    #[validate(length(min = 1, max = 80))]
    pub name: String,
}

#[derive(Deserialize, Validate, ToSchema)]
pub struct PushTokenBody {
    pub role: Role,
    #[validate(length(min = 1, max = 300))]
    pub expo_push_token: String,
}

/// Current user, roles and worker profile.
#[utoipa::path(get, path = "/api/v1/me", tag = "me", security(("bearer" = [])),
    responses((status = 200, body = MeResponse)))]
pub async fn get_me(
    State(st): State<AppState>,
    user: AuthUser,
) -> AppResult<axum::Json<MeResponse>> {
    let u = db::users::get(&st.db, user.id)
        .await?
        .ok_or_else(|| AppError::Unauthorized("user no longer exists".into()))?;
    let roles = db::users::roles(&st.db, user.id).await?;
    let worker_profile = db::users::worker_profile(&st.db, user.id).await?;
    Ok(axum::Json(MeResponse {
        user: u,
        roles,
        worker_profile,
    }))
}

/// Update the display name.
#[utoipa::path(patch, path = "/api/v1/me", tag = "me", security(("bearer" = [])), request_body = UpdateMe,
    responses((status = 200, body = User)))]
pub async fn patch_me(
    State(st): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateMe>,
) -> AppResult<axum::Json<User>> {
    let name = body.name.trim().to_string();
    UpdateMe { name: name.clone() }.validate()?;
    Ok(axum::Json(
        db::users::set_name(&st.db, user.id, &name).await?,
    ))
}

/// Register the Expo push token for one role.
#[utoipa::path(post, path = "/api/v1/me/push-token", tag = "me", security(("bearer" = [])), request_body = PushTokenBody,
    responses((status = 204)))]
pub async fn push_token(
    State(st): State<AppState>,
    user: AuthUser,
    Json(body): Json<PushTokenBody>,
) -> AppResult<StatusCode> {
    body.validate()?;
    match body.role {
        Role::Customer => {
            sqlx::query!(
                "insert into customer_profiles (user_id, expo_push_token) values ($1, $2)
                 on conflict (user_id) do update set expo_push_token = excluded.expo_push_token",
                user.id,
                body.expo_push_token
            )
            .execute(&st.db)
            .await?;
        }
        Role::Worker => {
            let res = sqlx::query!(
                "update worker_profiles set expo_push_token = $2 where user_id = $1",
                user.id,
                body.expo_push_token
            )
            .execute(&st.db)
            .await?;
            if res.rows_affected() == 0 {
                return Err(AppError::Forbidden("create a worker profile first".into()));
            }
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
