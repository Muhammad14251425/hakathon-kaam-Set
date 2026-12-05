//! Workers who become available AFTER a request was posted must still get it:
//! going online, finishing a job, or being freed by a cancellation.
mod common;

use axum::http::{Method, StatusCode};
use common::{LAT, LNG};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn worker_who_comes_online_later_sees_open_request(pool: PgPool) {
    let app = common::app(pool).await;
    let customer = app.customer().await;

    // Worker with a profile right next to the customer, but offline.
    let w = app.worker("ac", LAT, LNG, 3).await;
    let (status, _) = app
        .call(
            Method::PATCH,
            "/api/v1/worker/status",
            Some(&w.token),
            Some(json!({"is_online": false})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (rid, created) = app.create_request(&customer, "ac", 3).await;
    assert_eq!(
        created["dispatched_count"], 0,
        "offline worker must not be dispatched"
    );
    assert!(app.feed_ids(&w).await.is_empty());

    // Comes online after the request was posted.
    let (status, _) = app
        .call(
            Method::PATCH,
            "/api/v1/worker/status",
            Some(&w.token),
            Some(json!({"is_online": true})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(app.feed_ids(&w).await, vec![rid.clone()]);

    // And can now send an offer on it.
    let (status, body) = app.offer(&w, &rid, 3000, 30).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn worker_sees_requests_posted_while_busy_after_job_ends(pool: PgPool) {
    let app = common::app(pool).await;
    let w = app.worker("ac", LAT, LNG, 3).await;

    // Job 1: worker gets accepted and is busy.
    let c1 = app.customer().await;
    let (r1, _) = app.create_request(&c1, "ac", 3).await;
    let (_, offer) = app.offer(&w, &r1, 3000, 30).await;
    let (status, req) = app
        .post(
            &format!("/api/v1/requests/{r1}/accept"),
            Some(&c1.token),
            json!({"offer_id": offer["id"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{req}");
    let code = req["start_code"].as_str().expect("code").to_string();

    // While busy, two more requests are posted: not dispatched to the busy worker.
    let c2 = app.customer().await;
    let (r2, created) = app.create_request(&c2, "ac", 3).await;
    assert_eq!(
        created["dispatched_count"], 0,
        "busy worker must not be dispatched"
    );
    let c3 = app.customer().await;
    let (r3, _) = app.create_request(&c3, "ac", 3).await;
    assert!(
        !app.feed_ids(&w).await.contains(&r2),
        "still busy: feed must not catch up yet"
    );

    // Customer 3 gives up before the worker is free.
    let (status, _) = app
        .post(
            &format!("/api/v1/requests/{r3}/cancel"),
            Some(&c3.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    // Finish job 1.
    let (status, _) = app
        .post(
            &format!("/api/v1/worker/jobs/{r1}/start"),
            Some(&w.token),
            json!({"start_code": code}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, job) = app
        .post(
            &format!("/api/v1/worker/jobs/{r1}/complete"),
            Some(&w.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{job}");

    // Free again: the request posted while busy shows up; the cancelled one does not.
    let feed = app.feed_ids(&w).await;
    assert!(
        feed.contains(&r2),
        "request posted while busy must appear: {feed:?}"
    );
    assert!(!feed.contains(&r3), "cancelled request must not appear");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn worker_freed_by_customer_cancel_sees_other_requests(pool: PgPool) {
    let app = common::app(pool).await;
    let w = app.worker("ac", LAT, LNG, 3).await;

    let c1 = app.customer().await;
    let (r1, _) = app.create_request(&c1, "ac", 3).await;
    let (_, offer) = app.offer(&w, &r1, 3000, 30).await;
    let (status, _) = app
        .post(
            &format!("/api/v1/requests/{r1}/accept"),
            Some(&c1.token),
            json!({"offer_id": offer["id"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let c2 = app.customer().await;
    let (r2, _) = app.create_request(&c2, "ac", 3).await;

    // The customer of the accepted job cancels it: the worker is free.
    let (status, _) = app
        .post(
            &format!("/api/v1/requests/{r1}/cancel"),
            Some(&c1.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(app.feed_ids(&w).await.contains(&r2));
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn skipped_requests_stay_skipped_after_catch_up(pool: PgPool) {
    let app = common::app(pool).await;
    let customer = app.customer().await;
    let w = app.worker("ac", LAT, LNG, 3).await;
    let (rid, _) = app.create_request(&customer, "ac", 3).await;
    let (status, _) = app
        .post(
            &format!("/api/v1/worker/requests/{rid}/skip"),
            Some(&w.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Going offline and online again must not bring a skipped request back.
    for online in [false, true] {
        app.call(
            Method::PATCH,
            "/api/v1/worker/status",
            Some(&w.token),
            Some(json!({"is_online": online})),
        )
        .await;
    }
    assert!(app.feed_ids(&w).await.is_empty());
}
