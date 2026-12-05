use axum::{extract::State, http::StatusCode};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    auth::{AuthUser, WorkerUser},
    db,
    domain::{check_latlng, check_radius},
    error::{AppError, AppResult},
    extract::Json,
    models::WorkerProfile,
    services::realtime,
    state::AppState,
};

#[derive(Deserialize, ToSchema)]
pub struct WorkerProfileBody {
    pub trade_slug: String,
    pub name: Option<String>,
    pub cnic: Option<String>,
    pub experience_years: Option<i16>,
    pub bio: Option<String>,
    pub base_lat: f64,
    pub base_lng: f64,
    pub base_area_name: String,
    /// 1, 3 or 5
    pub work_radius_km: i16,
}

#[derive(Deserialize, ToSchema)]
pub struct WorkerStatusBody {
    pub is_online: bool,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
}

#[derive(Deserialize, ToSchema)]
pub struct LocationBody {
    pub lat: f64,
    pub lng: f64,
}

fn trim_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Create or update the caller's worker profile (worker onboarding).
#[utoipa::path(post, path = "/api/v1/worker/profile", tag = "worker", security(("bearer" = [])),
    request_body = WorkerProfileBody, responses((status = 200, body = WorkerProfile)))]
pub async fn upsert_profile(
    State(st): State<AppState>,
    user: AuthUser,
    Json(b): Json<WorkerProfileBody>,
) -> AppResult<axum::Json<WorkerProfile>> {
    check_latlng(b.base_lat, b.base_lng)?;
    check_radius(b.work_radius_km)?;
    let area = b.base_area_name.trim();
    if area.is_empty() || area.len() > 120 {
        return Err(AppError::validation("base_area_name is required"));
    }
    if let Some(y) = b.experience_years {
        if !(0..=70).contains(&y) {
            return Err(AppError::validation("experience_years must be 0..70"));
        }
    }
    let cnic = trim_opt(b.cnic);
    if let Some(c) = &cnic {
        let digits = c.chars().filter(|c| c.is_ascii_digit()).count();
        if digits != 13 || c.len() > 15 {
            return Err(AppError::validation("CNIC must have 13 digits"));
        }
    }
    let bio = trim_opt(b.bio);
    if bio.as_ref().is_some_and(|s| s.len() > 500) {
        return Err(AppError::validation("bio is too long"));
    }

    let mut tx = st.db.begin().await?;
    let trade_id = sqlx::query_scalar!("select id from trades where slug = $1", b.trade_slug)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::validation("unknown trade_slug"))?;
    if let Some(name) = trim_opt(b.name) {
        if name.len() > 80 {
            return Err(AppError::validation("name is too long"));
        }
        db::users::set_name(&mut *tx, user.id, &name).await?;
    }
    sqlx::query!(
        "insert into worker_profiles
           (user_id, trade_id, cnic, experience_years, bio, base_location, base_area_name, work_radius_km)
         values ($1, $2, $3, $4, $5, ST_SetSRID(ST_MakePoint($6, $7), 4326)::geography, $8, $9)
         on conflict (user_id) do update set
           trade_id = excluded.trade_id, cnic = excluded.cnic,
           experience_years = excluded.experience_years, bio = excluded.bio,
           base_location = excluded.base_location, base_area_name = excluded.base_area_name,
           work_radius_km = excluded.work_radius_km",
        user.id,
        trade_id,
        cnic,
        b.experience_years,
        bio,
        b.base_lng,
        b.base_lat,
        area,
        b.work_radius_km
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    db::requests::catch_up_worker(&st, user.id).await;
    let profile = db::users::worker_profile(&st.db, user.id)
        .await?
        .ok_or_else(|| AppError::not_found("worker profile"))?;
    Ok(axum::Json(profile))
}

/// Go online / offline. Going online with a location also updates the live location.
#[utoipa::path(patch, path = "/api/v1/worker/status", tag = "worker", security(("bearer" = [])),
    request_body = WorkerStatusBody, responses((status = 200, body = WorkerProfile)))]
pub async fn set_status(
    State(st): State<AppState>,
    worker: WorkerUser,
    Json(b): Json<WorkerStatusBody>,
) -> AppResult<axum::Json<WorkerProfile>> {
    let loc = match (b.lat, b.lng) {
        (Some(lat), Some(lng)) => {
            check_latlng(lat, lng)?;
            Some((lat, lng))
        }
        (None, None) => None,
        _ => return Err(AppError::validation("send both lat and lng")),
    };
    sqlx::query!(
        "update worker_profiles set
           is_online = $2,
           last_seen_at = now(),
           last_location = case when $3::float8 is null then last_location
                                else ST_SetSRID(ST_MakePoint($4, $3), 4326)::geography end
         where user_id = $1",
        worker.id,
        b.is_online,
        loc.map(|l| l.0),
        loc.map(|l| l.1),
    )
    .execute(&st.db)
    .await?;
    if b.is_online {
        // Just came online: show requests posted while offline.
        db::requests::catch_up_worker(&st, worker.id).await;
    }
    let profile = db::users::worker_profile(&st.db, worker.id)
        .await?
        .ok_or_else(|| AppError::not_found("worker profile"))?;
    Ok(axum::Json(profile))
}

/// Location heartbeat (every 30–60 s while online; every 15 s while a job is accepted).
#[utoipa::path(post, path = "/api/v1/worker/location", tag = "worker", security(("bearer" = [])),
    request_body = LocationBody, responses((status = 204)))]
pub async fn heartbeat(
    State(st): State<AppState>,
    worker: WorkerUser,
    Json(b): Json<LocationBody>,
) -> AppResult<StatusCode> {
    check_latlng(b.lat, b.lng)?;
    let updated_at = sqlx::query_scalar!(
        "update worker_profiles set
           last_location = ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography,
           last_seen_at = now()
         where user_id = $1
         returning last_seen_at as \"updated_at!\"",
        worker.id,
        b.lng,
        b.lat
    )
    .fetch_one(&st.db)
    .await?;
    // Stream the location to the customer while this worker's job is accepted (en route).
    let active = sqlx::query!(
        r#"select r.id, r.customer_id from job_requests r
           join offers o on o.id = r.accepted_offer_id
           where o.worker_id = $1 and r.status = 'accepted'"#,
        worker.id
    )
    .fetch_all(&st.db)
    .await?;
    for job in active {
        st.realtime
            .publish(
                job.customer_id,
                realtime::Event::WorkerLocation {
                    request_id: job.id,
                    lat: b.lat,
                    lng: b.lng,
                    updated_at,
                },
            )
            .await;
    }
    db::requests::catch_up_worker(&st, worker.id).await;
    Ok(StatusCode::NO_CONTENT)
}
