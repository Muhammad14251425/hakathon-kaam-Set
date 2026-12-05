use axum::{extract::State, http::StatusCode};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    auth::WorkerUser,
    db::{self, cursor::PageQuery},
    domain::{
        scoring::pct_positive,
        status::{next, OfferStatus, RequestStatus, Transition},
    },
    error::{AppError, AppResult},
    extract::{Json, Path, Query},
    models::{FeedItem, MyOffer, Page, WorkerJob},
    services::{
        events,
        push::Audience,
        realtime::Event,
        storage::{key_belongs_to, UploadKind},
    },
    state::AppState,
};

pub const START_CODE_MAX_ATTEMPTS: i16 = 5;
pub const START_CODE_LOCK_MINUTES: i32 = 10;
/// Individual `offer.new` pushes per request; after that one grouped push per minute.
const OFFER_PUSH_INDIVIDUAL: i64 = 3;

#[derive(Deserialize, ToSchema)]
pub struct OfferBody {
    /// 100..500000
    pub price_pkr: i32,
    /// 5..2880 ("Tomorrow" = 1440)
    pub eta_minutes: i32,
    pub voice_key: Option<String>,
    pub note: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct StartBody {
    pub start_code: String,
}

#[derive(Serialize, ToSchema)]
pub struct WorkerJobsPage {
    pub items: Vec<WorkerJob>,
    pub next_cursor: Option<String>,
    /// Sum of completed jobs' prices this calendar month (Asia/Karachi).
    pub month_earnings_pkr: i64,
    pub month_jobs: i64,
    pub pct_positive: Option<f64>,
}

/// Open requests dispatched to me and not skipped. PRIVACY: area + rounded distance only.
#[utoipa::path(get, path = "/api/v1/worker/feed", tag = "worker", security(("bearer" = [])),
    params(PageQuery), responses((status = 200, body = Page<FeedItem>)))]
pub async fn feed(
    State(st): State<AppState>,
    w: WorkerUser,
    Query(q): Query<PageQuery>,
) -> AppResult<axum::Json<Page<FeedItem>>> {
    let limit = q.limit();
    if q.bounds()?.0.is_none() {
        // First page: pick up requests posted while this worker was offline or busy.
        db::requests::catch_up_worker(&st, w.id).await;
    }
    let rows = db::requests::feed_items(&st, w.id, None, q.bounds()?, limit + 1).await?;
    let (items, next_cursor) = db::cursor::paginate(rows, limit, |r| (r.created_at, r.id));
    Ok(axum::Json(Page { items, next_cursor }))
}

/// Hide a request from my feed.
#[utoipa::path(post, path = "/api/v1/worker/requests/{id}/skip", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 204)))]
pub async fn skip(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let res = sqlx::query!(
        "update request_dispatches set skipped_at = coalesce(skipped_at, now())
         where request_id = $1 and worker_id = $2",
        id,
        w.id
    )
    .execute(&st.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::not_found("request"));
    }
    Ok(StatusCode::NO_CONTENT)
}

struct CleanOffer {
    price_pkr: i32,
    eta_minutes: i32,
    voice_key: Option<String>,
    note: Option<String>,
}

fn validate_offer(b: OfferBody, worker_id: Uuid) -> AppResult<CleanOffer> {
    if !(100..=500_000).contains(&b.price_pkr) {
        return Err(AppError::validation(
            "price_pkr must be between 100 and 500000",
        ));
    }
    if !(5..=2880).contains(&b.eta_minutes) {
        return Err(AppError::validation(
            "eta_minutes must be between 5 and 2880",
        ));
    }
    let voice_key = b.voice_key.filter(|k| !k.is_empty());
    if let Some(k) = &voice_key {
        if !key_belongs_to(k, worker_id, &[UploadKind::Voice]) {
            return Err(AppError::validation("voice_key is not yours"));
        }
    }
    let note = b
        .note
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty());
    if note.as_ref().is_some_and(|n| n.len() > 500) {
        return Err(AppError::validation("note is too long"));
    }
    Ok(CleanOffer {
        price_pkr: b.price_pkr,
        eta_minutes: b.eta_minutes,
        voice_key,
        note,
    })
}

async fn my_offer(st: &AppState, offer_id: Uuid) -> AppResult<MyOffer> {
    let r = sqlx::query!(
        r#"select id, price_pkr, eta_minutes, note, voice_key, status as "status: OfferStatus"
           from offers where id = $1"#,
        offer_id
    )
    .fetch_one(&st.db)
    .await?;
    Ok(MyOffer {
        id: r.id,
        price_pkr: r.price_pkr,
        eta_minutes: r.eta_minutes,
        note: r.note,
        voice_url: st.storage.presign_get_opt(r.voice_key.as_deref()).await?,
        status: r.status,
    })
}

/// Send an offer. The first offer moves the request to `receiving_offers`.
#[utoipa::path(post, path = "/api/v1/worker/requests/{id}/offers", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = OfferBody,
    responses((status = 201, body = MyOffer), (status = 409, body = crate::error::ErrorBody)))]
pub async fn create_offer(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(request_id): Path<Uuid>,
    Json(b): Json<OfferBody>,
) -> AppResult<(StatusCode, axum::Json<MyOffer>)> {
    let o = validate_offer(b, w.id)?;
    let mut tx = st.db.begin().await?;
    let r = sqlx::query!(
        r#"select r.status as "status: RequestStatus", r.customer_id
           from job_requests r
           join request_dispatches d on d.request_id = r.id and d.worker_id = $2
           where r.id = $1
           for update of r"#,
        request_id,
        w.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    if !r.status.accepts_offers() {
        return Err(AppError::invalid_state(format!(
            "this request is {} and no longer takes offers",
            r.status.as_str()
        )));
    }
    let existing = sqlx::query!(
        r#"select id, status as "status: OfferStatus" from offers
           where request_id = $1 and worker_id = $2 for update"#,
        request_id,
        w.id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let offer_id = match existing {
        Some(e) if e.status == OfferStatus::Withdrawn => {
            sqlx::query!(
                "update offers set status = 'active', price_pkr = $2, eta_minutes = $3,
                   voice_key = $4, note = $5, updated_at = now()
                 where id = $1",
                e.id,
                o.price_pkr,
                o.eta_minutes,
                o.voice_key,
                o.note
            )
            .execute(&mut *tx)
            .await?;
            e.id
        }
        Some(_) => {
            return Err(AppError::Conflict(
                "you already sent an offer; edit it instead".into(),
            ))
        }
        None => {
            let id = Uuid::now_v7();
            sqlx::query!(
                "insert into offers (id, request_id, worker_id, price_pkr, eta_minutes, voice_key, note)
                 values ($1, $2, $3, $4, $5, $6, $7)",
                id,
                request_id,
                w.id,
                o.price_pkr,
                o.eta_minutes,
                o.voice_key,
                o.note
            )
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    let new_status = if r.status == RequestStatus::Open {
        let to = next(r.status, Transition::FirstOffer)?;
        sqlx::query!(
            "update job_requests set status = $2 where id = $1",
            request_id,
            to as RequestStatus
        )
        .execute(&mut *tx)
        .await?;
        Some(to)
    } else {
        None
    };
    tx.commit().await?;

    // Realtime + push to the customer.
    if let Some(s) = new_status {
        st.realtime
            .publish(
                r.customer_id,
                Event::RequestStatus {
                    request_id,
                    status: s,
                },
            )
            .await;
    }
    match db::requests::customer_offer(&st, request_id, offer_id).await {
        Ok(offer) => {
            let body = format!(
                "{} · Rs {} · {} min",
                offer.worker.name.as_deref().unwrap_or("A worker"),
                offer.price_pkr,
                offer.eta_minutes
            );
            st.realtime
                .publish(r.customer_id, Event::OfferNew(Box::new(offer)))
                .await;
            push_offer(&st, r.customer_id, request_id, &body).await;
        }
        Err(e) => tracing::warn!(error = %e, "building offer event"),
    }
    Ok((
        StatusCode::CREATED,
        axum::Json(my_offer(&st, offer_id).await?),
    ))
}

/// Push for `offer.new`: the first 3 individually, then at most one grouped push a minute.
async fn push_offer(st: &AppState, customer_id: Uuid, request_id: Uuid, body: &str) {
    let mut redis = st.redis.clone();
    let count_key = format!("push:offers:{request_id}");
    let n: i64 = match redis.incr(&count_key, 1).await {
        Ok(n) => n,
        Err(e) => {
            tracing::warn!(error = %e, "offer push counter");
            return;
        }
    };
    let _: redis::RedisResult<()> = redis.expire(&count_key, 3600).await;
    let data = json!({"type": "offer.new", "request_id": request_id});
    if n <= OFFER_PUSH_INDIVIDUAL {
        st.push
            .notify(
                &st.db,
                customer_id,
                Audience::Customer,
                "New offer",
                body,
                data,
            )
            .await;
        return;
    }
    let group_key = format!("push:offers:grouped:{request_id}");
    let first: bool = redis::cmd("SET")
        .arg(&group_key)
        .arg(1)
        .arg("NX")
        .arg("EX")
        .arg(60)
        .query_async::<Option<String>>(&mut redis)
        .await
        .map(|r| r.is_some())
        .unwrap_or(false);
    if first {
        st.push
            .notify(
                &st.db,
                customer_id,
                Audience::Customer,
                "More offers",
                &format!("You have {n} offers. Pick the best one"),
                data,
            )
            .await;
    }
}

/// Lock the request of one of my offers; returns (request_id, request status, customer, offer status).
async fn lock_my_offer(
    tx: &mut sqlx::PgConnection,
    offer_id: Uuid,
    worker_id: Uuid,
) -> AppResult<(Uuid, RequestStatus, Uuid, OfferStatus)> {
    let request_id = sqlx::query_scalar!(
        "select request_id from offers where id = $1 and worker_id = $2",
        offer_id,
        worker_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("offer"))?;
    let r = sqlx::query!(
        r#"select status as "status: RequestStatus", customer_id from job_requests where id = $1 for update"#,
        request_id
    )
    .fetch_one(&mut *tx)
    .await?;
    let offer_status = sqlx::query_scalar!(
        r#"select status as "status: OfferStatus" from offers where id = $1 for update"#,
        offer_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if !r.status.accepts_offers() || offer_status != OfferStatus::Active {
        return Err(AppError::invalid_state(
            "this offer can no longer be changed",
        ));
    }
    Ok((request_id, r.status, r.customer_id, offer_status))
}

/// Edit my offer (until the request is accepted).
#[utoipa::path(put, path = "/api/v1/worker/offers/{id}", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = OfferBody,
    responses((status = 200, body = MyOffer), (status = 409, body = crate::error::ErrorBody)))]
pub async fn update_offer(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(offer_id): Path<Uuid>,
    Json(b): Json<OfferBody>,
) -> AppResult<axum::Json<MyOffer>> {
    let o = validate_offer(b, w.id)?;
    let mut tx = st.db.begin().await?;
    let (request_id, _, customer_id, _) = lock_my_offer(&mut tx, offer_id, w.id).await?;
    sqlx::query!(
        "update offers set price_pkr = $2, eta_minutes = $3, voice_key = $4, note = $5, updated_at = now()
         where id = $1",
        offer_id,
        o.price_pkr,
        o.eta_minutes,
        o.voice_key,
        o.note
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    match db::requests::customer_offer(&st, request_id, offer_id).await {
        Ok(offer) => {
            st.realtime
                .publish(customer_id, Event::OfferUpdated(Box::new(offer)))
                .await
        }
        Err(e) => tracing::warn!(error = %e, "building offer event"),
    }
    Ok(axum::Json(my_offer(&st, offer_id).await?))
}

/// Withdraw my offer.
#[utoipa::path(delete, path = "/api/v1/worker/offers/{id}", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 204), (status = 409, body = crate::error::ErrorBody)))]
pub async fn withdraw_offer(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(offer_id): Path<Uuid>,
) -> AppResult<StatusCode> {
    let mut tx = st.db.begin().await?;
    let (request_id, _, customer_id, _) = lock_my_offer(&mut tx, offer_id, w.id).await?;
    sqlx::query!(
        "update offers set status = 'withdrawn', updated_at = now() where id = $1",
        offer_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    st.realtime
        .publish(
            customer_id,
            Event::OfferWithdrawn {
                request_id,
                offer_id,
            },
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

/// My accepted jobs (all statuses) plus this month's earnings.
#[utoipa::path(get, path = "/api/v1/worker/jobs", tag = "worker", security(("bearer" = [])),
    params(PageQuery), responses((status = 200, body = WorkerJobsPage)))]
pub async fn jobs(
    State(st): State<AppState>,
    w: WorkerUser,
    Query(q): Query<PageQuery>,
) -> AppResult<axum::Json<WorkerJobsPage>> {
    let limit = q.limit();
    let rows = db::requests::worker_jobs(&st, w.id, None, q.bounds()?, limit + 1).await?;
    let (items, next_cursor) =
        db::cursor::paginate(rows, limit, |j| (j.accepted_at.unwrap_or_default(), j.id));
    let month = sqlx::query!(
        r#"select coalesce(sum(o.price_pkr), 0)::int8 as "earnings!", count(*) as "jobs!"
           from job_requests r join offers o on o.id = r.accepted_offer_id
           where o.worker_id = $1 and r.status in ('completed', 'rated')
             and r.completed_at >= (date_trunc('month', now() at time zone 'Asia/Karachi') at time zone 'Asia/Karachi')"#,
        w.id
    )
    .fetch_one(&st.db)
    .await?;
    let counts = sqlx::query!(
        "select thumbs_up, thumbs_down from worker_profiles where user_id = $1",
        w.id
    )
    .fetch_one(&st.db)
    .await?;
    Ok(axum::Json(WorkerJobsPage {
        items,
        next_cursor,
        month_earnings_pkr: month.earnings,
        month_jobs: month.jobs,
        pct_positive: pct_positive(counts.thumbs_up, counts.thumbs_down),
    }))
}

/// One of my accepted jobs (exact address included).
#[utoipa::path(get, path = "/api/v1/worker/jobs/{id}", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = WorkerJob), (status = 404, body = crate::error::ErrorBody)))]
pub async fn job(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<WorkerJob>> {
    Ok(axum::Json(db::requests::worker_job(&st, id, w.id).await?))
}

struct LockedJob {
    status: RequestStatus,
    customer_id: Uuid,
    start_code: Option<String>,
    attempts: i16,
    locked: bool,
}

async fn lock_my_job(
    tx: &mut sqlx::PgConnection,
    request_id: Uuid,
    worker_id: Uuid,
) -> AppResult<LockedJob> {
    let r = sqlx::query!(
        r#"select r.status as "status: RequestStatus", r.customer_id, r.start_code,
                  r.start_code_attempts,
                  coalesce(r.start_code_locked_until > now(), false) as "locked!"
           from job_requests r join offers o on o.id = r.accepted_offer_id
           where r.id = $1 and o.worker_id = $2
           for update of r"#,
        request_id,
        worker_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("job"))?;
    Ok(LockedJob {
        status: r.status,
        customer_id: r.customer_id,
        start_code: r.start_code,
        attempts: r.start_code_attempts,
        locked: r.locked,
    })
}

/// Enter the customer's 4-digit start code: `accepted -> in_progress`.
/// Wrong code: 422 `INVALID_START_CODE` with `attempts_left`; after 5 wrong tries: 423 `LOCKED` for 10 min.
#[utoipa::path(post, path = "/api/v1/worker/jobs/{id}/start", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), request_body = StartBody,
    responses((status = 200, body = WorkerJob), (status = 409, body = crate::error::ErrorBody),
              (status = 422, body = crate::error::ErrorBody), (status = 423, body = crate::error::ErrorBody)))]
pub async fn start(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(id): Path<Uuid>,
    Json(b): Json<StartBody>,
) -> AppResult<axum::Json<WorkerJob>> {
    let mut tx = st.db.begin().await?;
    let job = lock_my_job(&mut tx, id, w.id).await?;
    let to = next(job.status, Transition::Start)?;
    if job.locked {
        return Err(AppError::Locked(format!(
            "Too many wrong codes. Try again in {START_CODE_LOCK_MINUTES} minutes"
        )));
    }
    let given = b.start_code.trim();
    if job.start_code.as_deref().map(str::trim) != Some(given) {
        let attempts = job.attempts + 1;
        if attempts >= START_CODE_MAX_ATTEMPTS {
            sqlx::query!(
                "update job_requests set start_code_attempts = 0,
                   start_code_locked_until = now() + make_interval(mins => $2)
                 where id = $1",
                id,
                START_CODE_LOCK_MINUTES
            )
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query!(
                "update job_requests set start_code_attempts = $2 where id = $1",
                id,
                attempts
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        return Err(AppError::InvalidStartCode {
            attempts_left: i32::from((START_CODE_MAX_ATTEMPTS - attempts).max(0)),
        });
    }
    sqlx::query!(
        "update job_requests set status = $2, started_at = now(), start_code_attempts = 0,
           start_code_locked_until = null
         where id = $1",
        id,
        to as RequestStatus
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    events::job_status(&st, id, job.customer_id, w.id, to).await;
    Ok(axum::Json(db::requests::worker_job(&st, id, w.id).await?))
}

/// Mark the job done: `in_progress -> completed`.
#[utoipa::path(post, path = "/api/v1/worker/jobs/{id}/complete", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = WorkerJob), (status = 409, body = crate::error::ErrorBody)))]
pub async fn complete(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<WorkerJob>> {
    let mut tx = st.db.begin().await?;
    let job = lock_my_job(&mut tx, id, w.id).await?;
    let to = next(job.status, Transition::Complete)?;
    sqlx::query!(
        "update job_requests set status = $2, completed_at = now() where id = $1",
        id,
        to as RequestStatus
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    events::job_status(&st, id, job.customer_id, w.id, to).await;
    // Free again: show requests that were posted while this job was running.
    db::requests::catch_up_worker(&st, w.id).await;
    Ok(axum::Json(db::requests::worker_job(&st, id, w.id).await?))
}

/// The accepted worker cancels: `accepted -> cancelled`.
#[utoipa::path(post, path = "/api/v1/worker/jobs/{id}/cancel", tag = "worker", security(("bearer" = [])),
    params(("id" = Uuid, Path)), responses((status = 200, body = WorkerJob), (status = 409, body = crate::error::ErrorBody)))]
pub async fn cancel(
    State(st): State<AppState>,
    w: WorkerUser,
    Path(id): Path<Uuid>,
) -> AppResult<axum::Json<WorkerJob>> {
    let mut tx = st.db.begin().await?;
    let job = lock_my_job(&mut tx, id, w.id).await?;
    let to = next(job.status, Transition::WorkerCancel)?;
    sqlx::query!(
        "update job_requests set status = $2, cancelled_at = now(), cancelled_by = 'worker' where id = $1",
        id,
        to as RequestStatus
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    events::job_status(&st, id, job.customer_id, w.id, to).await;
    st.push
        .notify(
            &st.db,
            job.customer_id,
            Audience::Customer,
            "Worker cancelled",
            "Your worker cancelled the job. You can post the request again",
            json!({"type": "request.status", "request_id": id, "status": to}),
        )
        .await;
    db::requests::catch_up_worker(&st, w.id).await;
    Ok(axum::Json(db::requests::worker_job(&st, id, w.id).await?))
}
