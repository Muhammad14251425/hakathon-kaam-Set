//! Background sweepers, run every `JOBS_INTERVAL_SECS` (15 s) as tokio tasks.
//!
//! Each job is idempotent and safe to run on several instances at once: rows are claimed with
//! `FOR UPDATE SKIP LOCKED` inside a transaction, and events go out only after commit.

use std::{future::Future, time::Duration};

use uuid::Uuid;

use crate::{
    db,
    domain::{
        next_radius,
        status::{next, RequestStatus, Transition},
    },
    services::{events, realtime::Event},
    state::AppState,
};

const BATCH: i64 = 100;

pub fn spawn_all(st: AppState) {
    let every = Duration::from_secs(st.cfg.jobs_interval_secs.max(1));
    spawn_loop("radius_expander", every, st.clone(), radius_expander);
    spawn_loop("expirer", every, st.clone(), expirer);
    spawn_loop("presence_sweeper", every, st, presence_sweeper);
}

fn spawn_loop<F, Fut>(name: &'static str, every: Duration, st: AppState, job: F)
where
    F: Fn(AppState) -> Fut + Send + 'static,
    Fut: Future<Output = anyhow::Result<usize>> + Send,
{
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            match job(st.clone()).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(job = name, processed = n, "background job"),
                Err(e) => tracing::error!(job = name, error = ?e, "background job failed"),
            }
        }
    });
}

/// Open requests with no offers for 2 min: widen the radius one step (1 -> 3 -> 5) and
/// dispatch to the newly matching workers.
pub async fn radius_expander(st: AppState) -> anyhow::Result<usize> {
    let mut tx = st.db.begin().await?;
    let rows = sqlx::query!(
        r#"select id, search_radius_km, status as "status: RequestStatus"
           from job_requests
           where status = 'open' and search_radius_km < 5
             and coalesce(radius_expanded_at, created_at) < now() - interval '2 minutes'
           order by created_at
           limit $1
           for update skip locked"#,
        BATCH
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut dispatched: Vec<(Uuid, Vec<Uuid>)> = Vec::new();
    for r in &rows {
        let Some(radius) = next_radius(r.search_radius_km) else {
            continue;
        };
        next(r.status, Transition::ExpandRadius)?;
        sqlx::query!(
            "update job_requests set search_radius_km = $2, radius_expanded_at = now() where id = $1",
            r.id,
            radius
        )
        .execute(&mut *tx)
        .await?;
        let workers = db::requests::dispatch(&mut tx, r.id).await?;
        dispatched.push((r.id, workers));
    }
    tx.commit().await?;
    for (id, workers) in &dispatched {
        db::requests::notify_dispatched(&st, *id, workers).await;
    }
    Ok(rows.len())
}

/// Expire requests that were not accepted: after 10 min without active offers, or after 30 min
/// in any case. Active offers are closed.
pub async fn expirer(st: AppState) -> anyhow::Result<usize> {
    let mut tx = st.db.begin().await?;
    let rows = sqlx::query!(
        r#"select r.id, r.customer_id, r.status as "status: RequestStatus"
           from job_requests r
           where r.status in ('open', 'receiving_offers')
             and (r.created_at < now() - interval '30 minutes'
                  or (r.created_at < now() - interval '10 minutes'
                      and not exists (select 1 from offers o
                                      where o.request_id = r.id and o.status = 'active')))
           order by r.created_at
           limit $1
           for update of r skip locked"#,
        BATCH
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut closed_offers = Vec::new();
    for r in &rows {
        let to = next(r.status, Transition::Expire)?;
        sqlx::query!(
            "update job_requests set status = $2, cancelled_by = 'system' where id = $1",
            r.id,
            to as RequestStatus
        )
        .execute(&mut *tx)
        .await?;
        let closed = sqlx::query!(
            "update offers set status = 'closed', updated_at = now()
             where request_id = $1 and status = 'active' returning id, worker_id",
            r.id
        )
        .fetch_all(&mut *tx)
        .await?;
        closed_offers.extend(closed.into_iter().map(|c| (r.id, c.id, c.worker_id)));
    }
    tx.commit().await?;
    for r in &rows {
        events::request_ended(&st, r.id, r.customer_id, None, RequestStatus::Expired).await;
    }
    for (request_id, offer_id, worker_id) in closed_offers {
        st.realtime
            .publish(
                worker_id,
                Event::OfferClosed {
                    request_id,
                    offer_id,
                },
            )
            .await;
    }
    Ok(rows.len())
}

/// Workers not seen for 10 min go offline.
pub async fn presence_sweeper(st: AppState) -> anyhow::Result<usize> {
    let ids = sqlx::query_scalar!(
        r#"update worker_profiles set is_online = false
           where user_id in (
             select user_id from worker_profiles
             where is_online and (last_seen_at is null or last_seen_at < now() - interval '10 minutes')
             limit $1
             for update skip locked)
           returning user_id"#,
        BATCH
    )
    .fetch_all(&st.db)
    .await?;
    Ok(ids.len())
}
