use std::collections::HashMap;

use axum::{extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    auth::AuthUser,
    db::{self, cursor::PageQuery},
    domain::{
        check_latlng, check_radius,
        status::{next, RequestStatus, Transition},
    },
    error::{AppError, AppResult},
    extract::{Json, Path, Query},
    models::{AiIntake, Estimate, JobRequest, Page, RequestSummary},
    services::{
        events,
        storage::{key_belongs_to, UploadKind},
    },
    state::AppState,
};

#[derive(Deserialize, IntoParams)]
pub struct PreviewQuery {
    pub trade_slug: String,
    pub lat: f64,
    pub lng: f64,
}

#[derive(Serialize, ToSchema)]
pub struct LatLng {
    pub lat: f64,
    pub lng: f64,
}

#[derive(Serialize, ToSchema)]
pub struct PreviewResponse {
    /// Online matching workers per radius: keys "1", "3", "5".
    pub counts: HashMap<String, i64>,
    /// Coarse (3 decimals, ~100 m) locations of workers within 5 km.
    pub workers: Vec<LatLng>,
}

#[derive(Deserialize, ToSchema)]
pub struct CreateRequestBody {
    pub trade_slug: String,
    pub description: Option<String>,
    pub voice_key: Option<String>,
    #[serde(default)]
    pub media_keys: Vec<String>,
    pub lat: f64,
    pub lng: f64,
    pub address_text: String,
    pub area_name: String,
    /// 1, 3 or 5
    pub search_radius_km: i16,
    /// now | this_evening | tomorrow
    pub when_slot: String,
    pub ai_estimate: Option<Estimate>,
    /// Confirmed AI intake (from `/ai/confirm`). `trade_slug` must equal `problem.category`;
    /// the price tier is recomputed server-side.
    pub ai_intake: Option<AiIntake>,
}

/// How many online workers would get the request at 1, 3 and 5 km.
#[utoipa::path(get, path = "/api/v1/requests/preview-count", tag = "requests", security(("bearer" = [])),
    params(PreviewQuery), responses((status = 200, body = PreviewResponse)))]
pub async fn preview_count(
    State(st): State<AppState>,
    user: AuthUser,
    Query(q): Query<PreviewQuery>,
) -> AppResult<axum::Json<PreviewResponse>> {
    check_latlng(q.lat, q.lng)?;
    let p = db::requests::preview(&st, &q.trade_slug, q.lat, q.lng, user.id).await?;
    Ok(axum::Json(PreviewResponse {
        counts: p.counts,
        workers: p
            .workers
            .into_iter()
            .map(|(lat, lng)| LatLng { lat, lng })
            .collect(),
    }))
}

fn clean(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Create a request and dispatch it to matching workers.
#[utoipa::path(post, path = "/api/v1/requests", tag = "requests", security(("bearer" = [])),
    request_body = CreateRequestBody, responses((status = 201, body = JobRequest)))]
pub async fn create(
    State(st): State<AppState>,
    user: AuthUser,
    Json(b): Json<CreateRequestBody>,
) -> AppResult<(StatusCode, axum::Json<JobRequest>)> {
    check_latlng(b.lat, b.lng)?;
    check_radius(b.search_radius_km)?;
    if !matches!(b.when_slot.as_str(), "now" | "this_evening" | "tomorrow") {
        return Err(AppError::validation(
            "when_slot must be now, this_evening or tomorrow",
        ));
    }
    let ai_intake = match b.ai_intake {
        Some(i) => Some(crate::ai::intake::validate_for_request(
            &st.ai.cfg,
            i,
            &b.trade_slug,
        )?),
        None => None,
    };
    // AI requests use the problem title as the description.
    let description =
        clean(b.description).or_else(|| ai_intake.as_ref().map(|i| i.problem.title.clone()));
    if description.as_ref().is_some_and(|d| d.len() > 2000) {
        return Err(AppError::validation("description is too long"));
    }
    let voice_key = clean(b.voice_key);
    if let Some(k) = &voice_key {
        if !key_belongs_to(k, user.id, &[UploadKind::Voice]) {
            return Err(AppError::validation("voice_key is not yours"));
        }
    }
    if b.media_keys.len() > 5
        || b.media_keys
            .iter()
            .any(|k| !key_belongs_to(k, user.id, &[UploadKind::Image, UploadKind::Video]))
    {
        return Err(AppError::validation("invalid media_keys (max 5)"));
    }
    if description.is_none() && voice_key.is_none() && b.media_keys.is_empty() {
        return Err(AppError::validation(
            "add a voice note, a photo or video, or a description",
        ));
    }
    let address = b.address_text.trim();
    let area = b.area_name.trim();
    if address.is_empty() || address.len() > 300 || area.is_empty() || area.len() > 120 {
        return Err(AppError::validation(
            "address_text and area_name are required",
        ));
    }
    let ai_estimate = match &b.ai_estimate {
        Some(e) => {
            if e.price_min_pkr < 0 || e.price_max_pkr < e.price_min_pkr {
                return Err(AppError::validation("invalid ai_estimate price range"));
            }
            Some(serde_json::to_value(e).map_err(|e| AppError::Internal(e.into()))?)
        }
        None => None,
    };

    let ai_intake_json = match &ai_intake {
        Some(i) => Some(serde_json::to_value(i).map_err(|e| AppError::Internal(e.into()))?),
        None => None,
    };

    let mut tx = st.db.begin().await?;
    let trade_id = sqlx::query_scalar!("select id from trades where slug = $1", b.trade_slug)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::validation("unknown trade_slug"))?;
    let id = Uuid::now_v7();
    sqlx::query!(
        "insert into job_requests
           (id, customer_id, trade_id, description, voice_key, media_keys, location,
            address_text, area_name, search_radius_km, when_slot, ai_estimate, ai_intake)
         values ($1, $2, $3, $4, $5, $6, ST_SetSRID(ST_MakePoint($7, $8), 4326)::geography,
                 $9, $10, $11, $12, $13, $14)",
        id,
        user.id,
        trade_id,
        description,
        voice_key,
        &b.media_keys,
        b.lng,
        b.lat,
        address,
        area,
        b.search_radius_km,
        b.when_slot,
        ai_estimate,
        ai_intake_json
    )
    .execute(&mut *tx)
    .await?;
    let workers = db::requests::dispatch(&mut tx, id).await?;
    tx.commit().await?;

    db::requests::notify_dispatched(&st, id, &workers).await;
    let mut view = db::requests::customer_view(&st, id, user.id).await?;
    view.dispatched_count = Some(i64::try_from(workers.len()).unwrap_or(i64::MAX));
    Ok((StatusCode::CREATED, axum::Json(view)))
}

/// The customer's requests, newest first.
#[utoipa::path(get, path = "/api/v1/requests/mine", tag = "requests", security(("bearer" = [])),
    params(PageQuery), responses((status = 200, body = Page<RequestSummary>)))]
pub async fn mine(
    State(st): State<AppState>,
    user: AuthUser,
    Query(q): Query<PageQuery>,
) -> AppResult<axum::Json<Page<RequestSummary>>> {
    let limit = q.limit();
    let (ts, cid) = q.bounds()?;
    let rows = sqlx::query_as!(
        RequestSummary,
        r#"select r.id, r.status as "status: RequestStatus", t.slug as trade_slug,
                  t.name as trade_name, r.area_name, r.description,
                  (select count(*) from offers o
                    where o.request_id = r.id and o.status in ('active', 'accepted')) as "offer_count!",
                  ao.price_pkr as "accepted_price_pkr?", wu.name as worker_name, r.created_at
           from job_requests r
           join trades t on t.id = r.trade_id
           left join offers ao on ao.id = r.accepted_offer_id
           left join users wu on wu.id = ao.worker_id
           where r.customer_id = $1
             and ($2::timestamptz is null or (r.created_at, r.id) < ($2::timestamptz, $3::uuid))
           order by r.created_at desc, r.id desc
           limit $4"#,
        user.id,
        ts,
        cid,
        limit + 1
    )
    .fetch_all(&st.db)
    .await?;
    let (items, next_cursor) = db::cursor::paginate(rows, limit, |r| (r.created_at, r.id));
    Ok(axum::Json(Page { items, next_cursor }))
}

/// A request with its offers (owner only).
#[utoipa::path(get, path = "/api/v1/requests/{id}", tag = "requests", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = JobRequest), (status = 404, body = crate::error::ErrorBody)))]
pub async fn get_one(
    State(st): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<JobRequest>> {
    Ok(axum::Json(
        db::requests::customer_view(&st, id, user.id).await?,
    ))
}

/// Cancel a request (open, receiving offers, or accepted).
#[utoipa::path(post, path = "/api/v1/requests/{id}/cancel", tag = "requests", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = JobRequest), (status = 409, body = crate::error::ErrorBody)))]
pub async fn cancel(
    State(st): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<JobRequest>> {
    let mut tx = st.db.begin().await?;
    let r = sqlx::query!(
        r#"select status as "status: RequestStatus", accepted_offer_id
           from job_requests where id = $1 and customer_id = $2 for update"#,
        id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    let to = next(r.status, Transition::CustomerCancel)?;
    sqlx::query!(
        "update job_requests set status = $2, cancelled_at = now(), cancelled_by = 'customer' where id = $1",
        id,
        to as RequestStatus
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "update offers set status = 'closed', updated_at = now() where request_id = $1 and status = 'active'",
        id
    )
    .execute(&mut *tx)
    .await?;
    let accepted_worker = match r.accepted_offer_id {
        Some(oid) => {
            sqlx::query_scalar!("select worker_id from offers where id = $1", oid)
                .fetch_optional(&mut *tx)
                .await?
        }
        None => None,
    };
    tx.commit().await?;

    events::request_ended(&st, id, user.id, accepted_worker, to).await;
    if let Some(worker) = accepted_worker {
        // The customer cancelled an accepted job: that worker is free again.
        db::requests::catch_up_worker(&st, worker).await;
    }
    Ok(axum::Json(
        db::requests::customer_view(&st, id, user.id).await?,
    ))
}

#[derive(Deserialize, ToSchema)]
pub struct AcceptBody {
    pub offer_id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct WorkerLocation {
    pub lat: f64,
    pub lng: f64,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize, ToSchema)]
pub struct RatingBody {
    pub is_positive: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    pub comment: Option<String>,
}

pub const POSITIVE_TAGS: [&str; 5] = [
    "on_time",
    "fair_price",
    "clean_work",
    "polite",
    "fixed_first_time",
];
pub const NEGATIVE_TAGS: [&str; 5] = ["late", "overcharged", "messy", "rude", "not_fixed"];

fn new_start_code() -> String {
    use rand::Rng;
    format!("{:04}", rand::thread_rng().gen_range(0..10_000u32))
}

/// Accept an offer: `receiving_offers -> accepted`. Other offers close; the worker gets the
/// exact address; the customer gets a 4-digit start code.
#[utoipa::path(post, path = "/api/v1/requests/{id}/accept", tag = "requests", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = AcceptBody,
    responses((status = 200, body = JobRequest), (status = 409, body = crate::error::ErrorBody)))]
pub async fn accept(
    State(st): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<AcceptBody>,
) -> AppResult<axum::Json<JobRequest>> {
    let mut tx = st.db.begin().await?;
    let status = sqlx::query_scalar!(
        r#"select status as "status: RequestStatus" from job_requests
           where id = $1 and customer_id = $2 for update"#,
        id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    let to = next(status, Transition::Accept)?;
    let offer = sqlx::query!(
        r#"select worker_id, status as "status: crate::models::OfferStatus"
           from offers where id = $1 and request_id = $2 for update"#,
        b.offer_id,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("offer"))?;
    if offer.status != crate::models::OfferStatus::Active {
        return Err(AppError::invalid_state("this offer is no longer active"));
    }
    let busy = sqlx::query_scalar!(
        r#"select exists(
             select 1 from job_requests r join offers o on o.id = r.accepted_offer_id
             where o.worker_id = $1 and r.status in ('accepted', 'in_progress')) as "busy!""#,
        offer.worker_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if busy {
        return Err(AppError::Conflict(
            "this worker just took another job; pick another offer".into(),
        ));
    }
    sqlx::query!(
        "update job_requests set status = $2, accepted_offer_id = $3, start_code = $4,
           accepted_at = now(), start_code_attempts = 0, start_code_locked_until = null
         where id = $1",
        id,
        to as RequestStatus,
        b.offer_id,
        new_start_code()
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "update offers set status = 'accepted', updated_at = now() where id = $1",
        b.offer_id
    )
    .execute(&mut *tx)
    .await?;
    let closed = sqlx::query!(
        "update offers set status = 'closed', updated_at = now()
         where request_id = $1 and status = 'active' and id <> $2
         returning id, worker_id",
        id,
        b.offer_id
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    // Events: accepted worker, closed workers, everyone else notified, customer.
    match db::requests::worker_job(&st, id, offer.worker_id).await {
        Ok(job) => {
            let body = format!("Rs {} · {}", job.price_pkr, job.area_name);
            st.realtime
                .publish(offer.worker_id, events_offer_accepted(job))
                .await;
            st.push
                .notify(
                    &st.db,
                    offer.worker_id,
                    crate::services::push::Audience::Worker,
                    "Your offer was accepted",
                    &body,
                    serde_json::json!({"type": "offer.accepted", "request_id": id}),
                )
                .await;
        }
        Err(e) => tracing::warn!(error = %e, "building worker job"),
    }
    for c in &closed {
        st.realtime
            .publish(
                c.worker_id,
                crate::services::realtime::Event::OfferClosed {
                    request_id: id,
                    offer_id: c.id,
                },
            )
            .await;
    }
    let status_event = |s| crate::services::realtime::Event::RequestStatus {
        request_id: id,
        status: s,
    };
    st.realtime.publish(user.id, status_event(to)).await;
    st.realtime.publish(offer.worker_id, status_event(to)).await;
    if let Ok(workers) = db::requests::dispatched_workers(&st, id).await {
        for w in workers.into_iter().filter(|w| *w != offer.worker_id) {
            st.realtime.publish(w, status_event(to)).await;
        }
    }
    Ok(axum::Json(
        db::requests::customer_view(&st, id, user.id).await?,
    ))
}

fn events_offer_accepted(job: crate::models::WorkerJob) -> crate::services::realtime::Event {
    crate::services::realtime::Event::OfferAccepted(Box::new(job))
}

/// The accepted worker's last known location (while accepted / in progress), or null.
#[utoipa::path(get, path = "/api/v1/requests/{id}/worker-location", tag = "requests", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = Option<WorkerLocation>)))]
pub async fn worker_location(
    State(st): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<Option<WorkerLocation>>> {
    let r = sqlx::query!(
        r#"select r.status as "status: RequestStatus",
                  ST_Y(coalesce(wp.last_location, wp.base_location)::geometry) as lat,
                  ST_X(coalesce(wp.last_location, wp.base_location)::geometry) as lng,
                  wp.last_seen_at
           from job_requests r
           left join offers o on o.id = r.accepted_offer_id
           left join worker_profiles wp on wp.user_id = o.worker_id
           where r.id = $1 and r.customer_id = $2"#,
        id,
        user.id
    )
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    if !matches!(
        r.status,
        RequestStatus::Accepted | RequestStatus::InProgress
    ) {
        return Ok(axum::Json(None));
    }
    Ok(axum::Json(match (r.lat, r.lng) {
        (Some(lat), Some(lng)) => Some(WorkerLocation {
            lat,
            lng,
            updated_at: r.last_seen_at.unwrap_or_else(chrono::Utc::now),
        }),
        _ => None,
    }))
}

/// Validate rating tags against the thumb chosen. Returns the de-duplicated list.
pub fn check_tags(is_positive: bool, tags: &[String]) -> Result<Vec<String>, AppError> {
    let allowed: &[&str] = if is_positive {
        &POSITIVE_TAGS
    } else {
        &NEGATIVE_TAGS
    };
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        if !allowed.contains(&t.as_str()) {
            return Err(AppError::validation(format!(
                "tag `{t}` is not allowed for a {} rating",
                if is_positive {
                    "thumbs up"
                } else {
                    "thumbs down"
                }
            )));
        }
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    Ok(out)
}

/// Rate a completed job (once): `completed -> rated`. Updates the worker's counters.
#[utoipa::path(post, path = "/api/v1/requests/{id}/rating", tag = "requests", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = RatingBody,
    responses((status = 200, body = JobRequest), (status = 409, body = crate::error::ErrorBody)))]
pub async fn rate(
    State(st): State<AppState>,
    user: AuthUser,
    Path(id): Path<Uuid>,
    Json(b): Json<RatingBody>,
) -> AppResult<axum::Json<JobRequest>> {
    let tags = check_tags(b.is_positive, &b.tags)?;
    let comment = clean(b.comment);
    if comment.as_ref().is_some_and(|c| c.len() > 500) {
        return Err(AppError::validation("comment is too long"));
    }
    let mut tx = st.db.begin().await?;
    let r = sqlx::query!(
        r#"select r.status as "status: RequestStatus", o.worker_id as "worker_id?"
           from job_requests r left join offers o on o.id = r.accepted_offer_id
           where r.id = $1 and r.customer_id = $2
           for update of r"#,
        id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    let to = next(r.status, Transition::Rate)?;
    let worker_id = r
        .worker_id
        .ok_or_else(|| AppError::invalid_state("request has no worker"))?;
    sqlx::query!(
        "insert into ratings (request_id, customer_id, worker_id, is_positive, tags, comment)
         values ($1, $2, $3, $4, $5, $6)",
        id,
        user.id,
        worker_id,
        b.is_positive,
        &tags,
        comment
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "update worker_profiles set
           thumbs_up = thumbs_up + case when $2 then 1 else 0 end,
           thumbs_down = thumbs_down + case when $2 then 0 else 1 end,
           jobs_completed = jobs_completed + 1
         where user_id = $1",
        worker_id,
        b.is_positive
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "update job_requests set status = $2 where id = $1",
        id,
        to as RequestStatus
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    events::job_status(&st, id, user.id, worker_id, to).await;
    Ok(axum::Json(
        db::requests::customer_view(&st, id, user.id).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_follow_the_thumb() {
        assert!(check_tags(true, &["on_time".into(), "polite".into()]).is_ok());
        assert!(check_tags(true, &["late".into()]).is_err());
        assert!(check_tags(false, &["late".into(), "rude".into()]).is_ok());
        assert!(check_tags(false, &["on_time".into()]).is_err());
        assert_eq!(
            check_tags(true, &["polite".into(), "polite".into()])
                .expect("ok")
                .len(),
            1
        );
    }

    #[test]
    fn start_code_is_4_digits() {
        for _ in 0..100 {
            let c = new_start_code();
            assert_eq!(c.len(), 4);
            assert!(c.chars().all(|c| c.is_ascii_digit()));
        }
    }
}
