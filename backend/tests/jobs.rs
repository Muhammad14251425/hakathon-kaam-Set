mod common;

use common::{north, LAT, LNG};
use kaarigar::jobs;
use sqlx::PgPool;

async fn status(pool: &PgPool, id: &str) -> String {
    sqlx::query_scalar("select status::text from job_requests where id = $1::uuid")
        .bind(id)
        .fetch_one(pool)
        .await
        .expect("status")
}

async fn backdate(pool: &PgPool, id: &str, minutes: i32) {
    sqlx::query(
        "update job_requests set created_at = now() - make_interval(mins => $2),
           radius_expanded_at = case when radius_expanded_at is null then null
                                     else now() - make_interval(mins => $2) end
         where id = $1::uuid",
    )
    .bind(id)
    .bind(minutes)
    .execute(pool)
    .await
    .expect("backdate");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn radius_expands_1_3_5_and_dispatches_new_workers(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let c = app.customer().await;
    let at2 = app.worker("ac", north(LAT, 2.0), LNG, 5).await;
    let at4 = app.worker("ac", north(LAT, 4.0), LNG, 5).await;
    let (rid, body) = app.create_request(&c, "ac", 1).await;
    assert_eq!(body["dispatched_count"], 0);

    // Too young: nothing happens.
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        0
    );

    backdate(&pool, &rid, 3).await;
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        1
    );
    let (_, req) = app
        .get(&format!("/api/v1/requests/{rid}"), Some(&c.token))
        .await;
    assert_eq!(req["search_radius_km"], 3);
    assert_eq!(req["status"], "open");
    assert!(app.feed_ids(&at2).await.contains(&rid));
    assert!(!app.feed_ids(&at4).await.contains(&rid));

    // Just expanded: wait another 2 minutes.
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        0
    );
    backdate(&pool, &rid, 3).await;
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        1
    );
    assert!(app.feed_ids(&at4).await.contains(&rid));
    let dispatches: i64 =
        sqlx::query_scalar("select count(*) from request_dispatches where request_id = $1::uuid")
            .bind(&rid)
            .fetch_one(&pool)
            .await
            .expect("count");
    assert_eq!(dispatches, 2, "each worker dispatched once");

    // At 5 km there is nothing left to expand.
    backdate(&pool, &rid, 3).await;
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        0
    );

    // Requests with offers are not expanded.
    let (rid2, _) = app.create_request(&c, "ac", 3).await;
    let (s, _) = app.offer(&at2, &rid2, 3000, 30).await;
    assert_eq!(s, axum::http::StatusCode::CREATED);
    backdate(&pool, &rid2, 3).await;
    assert_eq!(
        jobs::radius_expander(app.state.clone()).await.expect("run"),
        0
    );
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn expirer_rules(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let c = app.customer().await;
    let w = app.worker("ac", north(LAT, 0.5), LNG, 3).await;
    let (no_offers, _) = app.create_request(&c, "ac", 1).await;
    let (with_offer, _) = app.create_request(&c, "ac", 1).await;
    let (s, offer) = app.offer(&w, &with_offer, 3000, 30).await;
    assert_eq!(s, axum::http::StatusCode::CREATED);

    backdate(&pool, &no_offers, 9).await;
    backdate(&pool, &with_offer, 11).await;
    assert_eq!(jobs::expirer(app.state.clone()).await.expect("run"), 0);

    backdate(&pool, &no_offers, 11).await;
    assert_eq!(jobs::expirer(app.state.clone()).await.expect("run"), 1);
    assert_eq!(status(&pool, &no_offers).await, "expired");
    assert_eq!(
        status(&pool, &with_offer).await,
        "receiving_offers",
        "kept open up to 30 min"
    );

    backdate(&pool, &with_offer, 31).await;
    assert_eq!(jobs::expirer(app.state.clone()).await.expect("run"), 1);
    assert_eq!(status(&pool, &with_offer).await, "expired");
    let offer_status: String =
        sqlx::query_scalar("select status::text from offers where id = $1::uuid")
            .bind(offer["id"].as_str().expect("id"))
            .fetch_one(&pool)
            .await
            .expect("offer");
    assert_eq!(offer_status, "closed");
    assert!(app.feed_ids(&w).await.is_empty());

    // Idempotent.
    assert_eq!(jobs::expirer(app.state.clone()).await.expect("run"), 0);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn jobs_skip_rows_locked_by_another_instance(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let c = app.customer().await;
    let (rid, _) = app.create_request(&c, "ac", 1).await;
    backdate(&pool, &rid, 11).await;

    // Another instance holds the row lock.
    let mut other = pool.begin().await.expect("tx");
    sqlx::query("select id from job_requests where id = $1::uuid for update")
        .bind(&rid)
        .execute(&mut *other)
        .await
        .expect("lock");
    assert_eq!(
        jobs::expirer(app.state.clone()).await.expect("run"),
        0,
        "skipped, not blocked"
    );
    other.rollback().await.expect("rollback");
    assert_eq!(jobs::expirer(app.state.clone()).await.expect("run"), 1);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn presence_sweeper_sets_stale_workers_offline(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let fresh = app.worker("ac", LAT, LNG, 3).await;
    let stale = app.worker("ac", LAT, LNG, 3).await;
    sqlx::query(
        "update worker_profiles set last_seen_at = now() - interval '11 minutes' where user_id = $1::uuid",
    )
    .bind(&stale.user_id)
    .execute(&pool)
    .await
    .expect("stale");
    assert_eq!(
        jobs::presence_sweeper(app.state.clone())
            .await
            .expect("run"),
        1
    );
    let online: Vec<(String, bool)> =
        sqlx::query_as("select user_id::text, is_online from worker_profiles order by user_id")
            .fetch_all(&pool)
            .await
            .expect("rows");
    for (id, is_online) in online {
        assert_eq!(is_online, id == fresh.user_id, "{id}");
    }
    assert_eq!(
        jobs::presence_sweeper(app.state.clone())
            .await
            .expect("run"),
        0
    );
}
