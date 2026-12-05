//! Job request queries and view builders (customer view, worker feed, worker job).

use std::collections::HashMap;

use uuid::Uuid;

use crate::{
    domain::{round_km, scoring},
    error::{AppError, AppResult},
    models::{
        AiIntake, Estimate, FeedItem, JobRequest, MyOffer, Offer, OfferStatus, RatingView,
        RequestStatus, WorkerJob, WorkerPublic, WorkerRatingView,
    },
    services::estimate::mock_for_trade,
    state::AppState,
};

/// SQL fragment: the worker is free (no accepted / in-progress job). Expects alias `wp`.
pub const WORKER_IS_FREE: &str = "not exists (
    select 1 from job_requests busy join offers bo on bo.id = busy.accepted_offer_id
    where bo.worker_id = wp.user_id and busy.status in ('accepted','in_progress'))";

pub fn parse_estimate(v: Option<serde_json::Value>) -> Option<Estimate> {
    v.and_then(|v| serde_json::from_value(v).ok())
}

pub fn parse_ai_intake(v: Option<serde_json::Value>) -> Option<AiIntake> {
    v.and_then(|v| serde_json::from_value(v).ok())
}

/// Median price used for scoring: the AI price tier's midpoint (fixed range), else the
/// request's estimate, else the mock estimate for its trade.
fn median_price(intake: Option<&AiIntake>, estimate: Option<&Estimate>, trade_slug: &str) -> i32 {
    intake
        .and_then(|i| i.price_tier.midpoint())
        .or_else(|| estimate.map(Estimate::median_price))
        .unwrap_or_else(|| mock_for_trade(trade_slug).median_price())
}

/// Offers on a request as the customer sees them (active + accepted), best match first.
pub async fn customer_offers(st: &AppState, request_id: Uuid) -> AppResult<Vec<Offer>> {
    let req = sqlx::query!(
        "select r.ai_estimate, r.ai_intake, t.slug from job_requests r join trades t on t.id = r.trade_id where r.id = $1",
        request_id
    )
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;
    let estimate = parse_estimate(req.ai_estimate);
    let intake = parse_ai_intake(req.ai_intake);
    let median = median_price(intake.as_ref(), estimate.as_ref(), &req.slug);

    let rows = sqlx::query!(
        r#"select o.id, o.request_id, o.price_pkr, o.eta_minutes, o.voice_key, o.note,
                  o.status as "status: OfferStatus", o.created_at, o.updated_at,
                  u.id as worker_id, u.name as worker_name, t.slug as trade_slug, t.name as trade_name,
                  wp.thumbs_up, wp.thumbs_down, wp.jobs_completed, wp.experience_years,
                  ST_Distance(r.location, coalesce(wp.last_location, wp.base_location)) as "distance_m!"
           from offers o
           join job_requests r on r.id = o.request_id
           join users u on u.id = o.worker_id
           join worker_profiles wp on wp.user_id = o.worker_id
           join trades t on t.id = wp.trade_id
           where o.request_id = $1 and o.status in ('active', 'accepted')"#,
        request_id
    )
    .fetch_all(&st.db)
    .await?;

    let mut offers = Vec::with_capacity(rows.len());
    for r in rows {
        let score = scoring::best_match_score(
            r.thumbs_up,
            r.thumbs_down,
            r.price_pkr,
            median,
            r.eta_minutes,
        );
        offers.push(Offer {
            id: r.id,
            request_id: r.request_id,
            worker: WorkerPublic {
                id: r.worker_id,
                name: r.worker_name,
                trade_slug: r.trade_slug,
                trade_name: r.trade_name,
                thumbs_up: r.thumbs_up,
                thumbs_down: r.thumbs_down,
                pct_positive: scoring::pct_positive(r.thumbs_up, r.thumbs_down),
                jobs_completed: r.jobs_completed,
                experience_years: r.experience_years,
            },
            price_pkr: r.price_pkr,
            eta_minutes: r.eta_minutes,
            voice_url: st.storage.presign_get_opt(r.voice_key.as_deref()).await?,
            note: r.note,
            status: r.status,
            distance_km: round_km(r.distance_m),
            best_match_score: score,
            is_best_match: false,
            created_at: r.created_at,
            updated_at: r.updated_at,
        });
    }
    offers.sort_by(|a, b| {
        b.best_match_score
            .total_cmp(&a.best_match_score)
            .then(a.created_at.cmp(&b.created_at))
    });
    let scores: Vec<f64> = offers.iter().map(|o| o.best_match_score).collect();
    if let Some(i) = scoring::best_index(&scores) {
        offers[i].is_best_match = true;
    }
    Ok(offers)
}

/// One offer as the customer sees it (for realtime events).
pub async fn customer_offer(st: &AppState, request_id: Uuid, offer_id: Uuid) -> AppResult<Offer> {
    customer_offers(st, request_id)
        .await?
        .into_iter()
        .find(|o| o.id == offer_id)
        .ok_or_else(|| AppError::not_found("offer"))
}

/// The full customer view of a request. Only the owner may call this.
pub async fn customer_view(
    st: &AppState,
    request_id: Uuid,
    customer_id: Uuid,
) -> AppResult<JobRequest> {
    let r = sqlx::query!(
        r#"select r.id, r.status as "status: RequestStatus", t.slug as trade_slug, t.name as trade_name,
                  r.description, r.voice_key, r.media_keys,
                  ST_Y(r.location::geometry) as "lat!", ST_X(r.location::geometry) as "lng!",
                  r.address_text, r.area_name, r.search_radius_km, r.when_slot, r.ai_estimate,
                  r.ai_intake, r.accepted_offer_id, r.start_code, r.created_at, r.accepted_at, r.started_at,
                  r.completed_at,
                  ra.is_positive as "rating_positive?", ra.tags as "rating_tags?", ra.comment as rating_comment
           from job_requests r
           join trades t on t.id = r.trade_id
           left join ratings ra on ra.request_id = r.id
           where r.id = $1 and r.customer_id = $2"#,
        request_id,
        customer_id
    )
    .fetch_optional(&st.db)
    .await?
    .ok_or_else(|| AppError::not_found("request"))?;

    let offers = customer_offers(st, request_id).await?;
    let accepted_offer = r
        .accepted_offer_id
        .and_then(|id| offers.iter().find(|o| o.id == id).cloned());
    let accepted_worker_phone = match &accepted_offer {
        Some(o) => {
            sqlx::query_scalar!("select phone from users where id = $1", o.worker.id)
                .fetch_optional(&st.db)
                .await?
        }
        None => None,
    };
    let revealed = matches!(
        r.status,
        RequestStatus::Accepted | RequestStatus::InProgress
    );

    Ok(JobRequest {
        id: r.id,
        status: r.status,
        trade_slug: r.trade_slug,
        trade_name: r.trade_name,
        description: r.description,
        voice_url: st.storage.presign_get_opt(r.voice_key.as_deref()).await?,
        media_urls: st.storage.presign_get_all(&r.media_keys).await?,
        lat: r.lat,
        lng: r.lng,
        address_text: r.address_text,
        area_name: r.area_name,
        search_radius_km: r.search_radius_km,
        when_slot: r.when_slot,
        ai_estimate: parse_estimate(r.ai_estimate),
        ai_intake: parse_ai_intake(r.ai_intake),
        offers,
        accepted_offer,
        accepted_worker_phone,
        start_code: if revealed { r.start_code } else { None },
        rating: r.rating_positive.map(|p| RatingView {
            is_positive: p,
            tags: r.rating_tags.unwrap_or_default(),
            comment: r.rating_comment,
        }),
        created_at: r.created_at,
        accepted_at: r.accepted_at,
        started_at: r.started_at,
        completed_at: r.completed_at,
        dispatched_count: None,
    })
}

/// Feed rows for a worker. With `only` set, returns just that request (for `request.new`).
/// PRIVACY: selects area name and rounded distance only, never location or address.
pub async fn feed_items(
    st: &AppState,
    worker_id: Uuid,
    only: Option<Uuid>,
    before: (Option<chrono::DateTime<chrono::Utc>>, Option<Uuid>),
    limit: i64,
) -> AppResult<Vec<FeedItem>> {
    let rows = sqlx::query!(
        r#"select r.id, r.status as "status: RequestStatus", t.slug as trade_slug, t.name as trade_name,
                  r.description, r.voice_key, r.media_keys, r.area_name, r.when_slot, r.ai_estimate,
                  r.ai_intake, r.created_at,
                  ST_Distance(r.location, coalesce(wp.last_location, wp.base_location)) as "distance_m!",
                  o.id as "offer_id?", o.price_pkr as "offer_price?", o.eta_minutes as "offer_eta?",
                  o.note as offer_note, o.voice_key as offer_voice_key,
                  o.status as "offer_status?: OfferStatus"
           from request_dispatches d
           join job_requests r on r.id = d.request_id
           join trades t on t.id = r.trade_id
           join worker_profiles wp on wp.user_id = d.worker_id
           left join offers o on o.request_id = r.id and o.worker_id = d.worker_id
           where d.worker_id = $1
             and d.skipped_at is null
             and r.status in ('open', 'receiving_offers')
             and ($2::uuid is null or r.id = $2)
             and ($3::timestamptz is null or (r.created_at, r.id) < ($3::timestamptz, $4::uuid))
           order by r.created_at desc, r.id desc
           limit $5"#,
        worker_id,
        only,
        before.0,
        before.1,
        limit
    )
    .fetch_all(&st.db)
    .await?;

    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let my_offer = match (r.offer_id, r.offer_price, r.offer_eta, r.offer_status) {
            (Some(id), Some(price_pkr), Some(eta_minutes), Some(status)) => Some(MyOffer {
                id,
                price_pkr,
                eta_minutes,
                note: r.offer_note,
                voice_url: st
                    .storage
                    .presign_get_opt(r.offer_voice_key.as_deref())
                    .await?,
                status,
            }),
            _ => None,
        };
        items.push(FeedItem {
            id: r.id,
            status: r.status,
            trade_slug: r.trade_slug,
            trade_name: r.trade_name,
            description: r.description,
            voice_url: st.storage.presign_get_opt(r.voice_key.as_deref()).await?,
            media_urls: st.storage.presign_get_all(&r.media_keys).await?,
            area_name: r.area_name,
            distance_km: round_km(r.distance_m),
            when_slot: r.when_slot,
            ai_estimate: parse_estimate(r.ai_estimate),
            ai_intake: parse_ai_intake(r.ai_intake),
            created_at: r.created_at,
            my_offer,
        });
    }
    Ok(items)
}

/// A job as the accepted worker sees it. Only the accepted worker may call this.
pub async fn worker_job(st: &AppState, request_id: Uuid, worker_id: Uuid) -> AppResult<WorkerJob> {
    let mut jobs = worker_jobs(st, worker_id, Some(request_id), (None, None), 1).await?;
    jobs.pop().ok_or_else(|| AppError::not_found("job"))
}

/// Jobs where the worker's offer was accepted, newest first.
pub async fn worker_jobs(
    st: &AppState,
    worker_id: Uuid,
    only: Option<Uuid>,
    before: (Option<chrono::DateTime<chrono::Utc>>, Option<Uuid>),
    limit: i64,
) -> AppResult<Vec<WorkerJob>> {
    let rows = sqlx::query!(
        r#"select r.id, r.status as "status: RequestStatus", t.slug as trade_slug, t.name as trade_name,
                  r.description, r.voice_key,
                  ST_Y(r.location::geometry) as "lat!", ST_X(r.location::geometry) as "lng!",
                  r.address_text, r.area_name, cu.name as customer_name, cu.phone as customer_phone,
                  o.price_pkr, o.eta_minutes, r.accepted_at, r.started_at, r.completed_at,
                  ra.is_positive as "rating_positive?", ra.tags as "rating_tags?"
           from job_requests r
           join offers o on o.id = r.accepted_offer_id
           join trades t on t.id = r.trade_id
           join users cu on cu.id = r.customer_id
           left join ratings ra on ra.request_id = r.id
           where o.worker_id = $1
             and ($2::uuid is null or r.id = $2)
             and ($3::timestamptz is null or (r.accepted_at, r.id) < ($3::timestamptz, $4::uuid))
           order by r.accepted_at desc, r.id desc
           limit $5"#,
        worker_id,
        only,
        before.0,
        before.1,
        limit
    )
    .fetch_all(&st.db)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(WorkerJob {
            id: r.id,
            status: r.status,
            trade_slug: r.trade_slug,
            trade_name: r.trade_name,
            description: r.description,
            voice_url: st.storage.presign_get_opt(r.voice_key.as_deref()).await?,
            lat: r.lat,
            lng: r.lng,
            address_text: r.address_text,
            area_name: r.area_name,
            customer_first_name: r
                .customer_name
                .as_deref()
                .and_then(|n| n.split_whitespace().next())
                .map(str::to_string),
            customer_phone: r.customer_phone,
            price_pkr: r.price_pkr,
            eta_minutes: r.eta_minutes,
            accepted_at: r.accepted_at,
            started_at: r.started_at,
            completed_at: r.completed_at,
            rating: r.rating_positive.map(|p| WorkerRatingView {
                is_positive: p,
                tags: r.rating_tags.unwrap_or_default(),
            }),
        });
    }
    Ok(out)
}

/// Insert dispatch rows for every matching worker not yet notified; returns the new worker ids.
///
/// Matching: same trade, online and seen in the last 10 min, base location within
/// `LEAST(search radius, work radius)`, not the customer, and not busy with another job.
pub async fn dispatch(tx: &mut sqlx::PgConnection, request_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"insert into request_dispatches (request_id, worker_id)
           select r.id, wp.user_id
           from job_requests r
           join worker_profiles wp on wp.trade_id = r.trade_id
           where r.id = $1
             and wp.is_online
             and wp.last_seen_at > now() - interval '10 minutes'
             and ST_DWithin(wp.base_location, r.location, least(r.search_radius_km, wp.work_radius_km) * 1000)
             and wp.user_id <> r.customer_id
             and not exists (
               select 1 from job_requests busy join offers bo on bo.id = busy.accepted_offer_id
               where bo.worker_id = wp.user_id and busy.status in ('accepted', 'in_progress'))
           on conflict do nothing
           returning worker_id as "worker_id!""#,
        request_id
    )
    .fetch_all(&mut *tx)
    .await
}

/// The reverse of [`dispatch`]: match ONE worker against every open request.
///
/// `dispatch` only runs when a request is created (and when its radius widens), so a worker who
/// comes online, finishes or loses a job, moves, or widens their radius afterwards would never see
/// requests that are already open. Same matching rules as `dispatch`; skipped requests stay skipped
/// (the dispatch row already exists). Returns the newly dispatched request ids.
pub async fn dispatch_to_worker(db: &sqlx::PgPool, worker_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"insert into request_dispatches (request_id, worker_id)
           select r.id, wp.user_id
           from worker_profiles wp
           join job_requests r on r.trade_id = wp.trade_id
           where wp.user_id = $1
             and r.status in ('open', 'receiving_offers')
             and wp.is_online
             and wp.last_seen_at > now() - interval '10 minutes'
             and ST_DWithin(wp.base_location, r.location, least(r.search_radius_km, wp.work_radius_km) * 1000)
             and r.customer_id <> wp.user_id
             and not exists (
               select 1 from job_requests busy join offers bo on bo.id = busy.accepted_offer_id
               where bo.worker_id = wp.user_id and busy.status in ('accepted', 'in_progress'))
           on conflict do nothing
           returning request_id as "request_id!""#,
        worker_id
    )
    .fetch_all(db)
    .await
}

/// Catch a worker up on open requests they now qualify for, and notify them (event + push).
/// Best effort: errors are logged, never returned to the caller.
pub async fn catch_up_worker(st: &AppState, worker_id: Uuid) {
    match dispatch_to_worker(&st.db, worker_id).await {
        Ok(ids) => {
            for id in ids {
                notify_dispatched(st, id, &[worker_id]).await;
            }
        }
        Err(e) => tracing::warn!(error = %e, %worker_id, "catch-up dispatch failed"),
    }
}

/// After a dispatch has been committed: send `request.new` + push to each new worker.
pub async fn notify_dispatched(st: &AppState, request_id: Uuid, workers: &[Uuid]) {
    for &w in workers {
        match feed_items(st, w, Some(request_id), (None, None), 1).await {
            Ok(mut items) => {
                if let Some(item) = items.pop() {
                    let body = format!(
                        "{} · {} km · {}",
                        item.trade_name, item.distance_km, item.area_name
                    );
                    st.realtime
                        .publish(
                            w,
                            crate::services::realtime::Event::RequestNew(Box::new(item)),
                        )
                        .await;
                    st.push
                        .notify(
                            &st.db,
                            w,
                            crate::services::push::Audience::Worker,
                            "New job request nearby",
                            &body,
                            serde_json::json!({"type": "request.new", "request_id": request_id}),
                        )
                        .await;
                }
            }
            Err(e) => tracing::warn!(error = %e, %w, "building feed item for dispatch"),
        }
    }
}

/// Workers notified about a request (for cancel / expiry events).
pub async fn dispatched_workers(st: &AppState, request_id: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"select worker_id as "worker_id!" from request_dispatches where request_id = $1"#,
        request_id
    )
    .fetch_all(&st.db)
    .await
}

/// Count of online matching workers per radius and their coarse locations (3 decimals ~ 100 m).
pub struct Preview {
    pub counts: HashMap<String, i64>,
    pub workers: Vec<(f64, f64)>,
}

pub async fn preview(
    st: &AppState,
    trade_slug: &str,
    lat: f64,
    lng: f64,
    customer_id: Uuid,
) -> AppResult<Preview> {
    let rows = sqlx::query!(
        r#"select
             ST_Distance(wp.base_location, p.g) as "dist_m!",
             wp.work_radius_km,
             round(ST_Y(wp.base_location::geometry)::numeric, 3)::float8 as "lat!",
             round(ST_X(wp.base_location::geometry)::numeric, 3)::float8 as "lng!"
           from worker_profiles wp
           join trades t on t.id = wp.trade_id
           cross join (select ST_SetSRID(ST_MakePoint($2, $3), 4326)::geography as g) p
           where t.slug = $1
             and wp.is_online
             and wp.last_seen_at > now() - interval '10 minutes'
             and wp.user_id <> $4
             and ST_DWithin(wp.base_location, p.g, 5000)
             and not exists (
               select 1 from job_requests busy join offers bo on bo.id = busy.accepted_offer_id
               where bo.worker_id = wp.user_id and busy.status in ('accepted', 'in_progress'))"#,
        trade_slug,
        lng,
        lat,
        customer_id
    )
    .fetch_all(&st.db)
    .await?;
    let mut counts = HashMap::new();
    for r in crate::domain::RADII {
        let n = rows
            .iter()
            .filter(|w| w.dist_m <= f64::from(r.min(w.work_radius_km)) * 1000.0)
            .count();
        counts.insert(r.to_string(), i64::try_from(n).unwrap_or(i64::MAX));
    }
    let workers = rows
        .iter()
        .filter(|w| w.dist_m <= f64::from(w.work_radius_km) * 1000.0)
        .map(|w| (w.lat, w.lng))
        .collect();
    Ok(Preview { counts, workers })
}
