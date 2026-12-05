mod common;

use std::time::Duration;

use axum::http::{Method, StatusCode};
use common::{north, Session, TestApp, ADDRESS, LAT, LNG};
use futures::StreamExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio_tungstenite::{connect_async, tungstenite::Message};

async fn expect_event(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    kind: &str,
) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {kind}"))
            .expect("open")
            .expect("msg");
        if let Message::Text(t) = msg {
            let v: Value = serde_json::from_str(t.as_str()).expect("json");
            if v["type"] == kind {
                return v;
            }
        }
    }
}

async fn post(app: &TestApp, uri: &str, s: &Session, body: Value) -> (StatusCode, Value) {
    app.post(uri, Some(&s.token), body).await
}

fn assert_409(res: (StatusCode, Value), what: &str) {
    assert_eq!(res.0, StatusCode::CONFLICT, "{what}: {}", res.1);
    assert_eq!(res.1["error"]["code"], "INVALID_STATE", "{what}");
}

/// Request with offers from two workers; returns (request id, offer of w1, offer of w2).
async fn setup(app: &TestApp, c: &Session, w1: &Session, w2: &Session) -> (String, String, String) {
    let (rid, _) = app.create_request(c, "ac", 3).await;
    let (_, o1) = app.offer(w1, &rid, 3000, 30).await;
    let (_, o2) = app.offer(w2, &rid, 2800, 45).await;
    (
        rid,
        o1["id"].as_str().expect("id").to_string(),
        o2["id"].as_str().expect("id").to_string(),
    )
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn full_happy_path(pool: PgPool) {
    let app = common::app(pool).await;
    let addr = app.serve().await;
    let c = app.customer().await;
    app.call(
        Method::PATCH,
        "/api/v1/me",
        Some(&c.token),
        Some(json!({"name": "Ayesha Khan"})),
    )
    .await;
    let w1 = app.worker("ac", north(LAT, 0.6), LNG, 3).await;
    let w2 = app.worker("ac", north(LAT, 1.1), LNG, 3).await;
    let (mut ws1, _) = connect_async(format!("ws://{addr}/api/v1/ws?token={}", w1.token))
        .await
        .expect("ws1");
    let (mut ws2, _) = connect_async(format!("ws://{addr}/api/v1/ws?token={}", w2.token))
        .await
        .expect("ws2");
    let (mut cws, _) = connect_async(format!("ws://{addr}/api/v1/ws?token={}", c.token))
        .await
        .expect("cws");
    tokio::time::sleep(Duration::from_millis(200)).await;

    let (rid, o1, o2) = setup(&app, &c, &w1, &w2).await;

    // Before accept the worker cannot see the job.
    let (status, _) = app
        .get(&format!("/api/v1/worker/jobs/{rid}"), Some(&w1.token))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Accept w1.
    let (status, req) = post(
        &app,
        &format!("/api/v1/requests/{rid}/accept"),
        &c,
        json!({"offer_id": o1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{req}");
    assert_eq!(req["status"], "accepted");
    assert_eq!(req["accepted_offer"]["id"], o1.as_str());
    assert_eq!(req["accepted_offer"]["status"], "accepted");
    assert_eq!(req["accepted_worker_phone"], w1.phone.as_str());
    let code = req["start_code"].as_str().expect("start code").to_string();
    assert!(code.len() == 4 && code.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(
        req["offers"].as_array().expect("offers").len(),
        1,
        "other offer closed"
    );

    let ev = expect_event(&mut ws1, "offer.accepted").await;
    assert_eq!(ev["data"]["address_text"], ADDRESS);
    assert_eq!(ev["data"]["customer_first_name"], "Ayesha");
    assert!(
        ev["data"].get("start_code").is_none(),
        "start code only for the customer"
    );
    let ev = expect_event(&mut ws2, "offer.closed").await;
    assert_eq!(ev["data"]["offer_id"], o2.as_str());
    while expect_event(&mut cws, "request.status").await["data"]["status"] != "accepted" {}

    // Exact location only for the accepted worker.
    let (status, job) = app
        .get(&format!("/api/v1/worker/jobs/{rid}"), Some(&w1.token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job["address_text"], ADDRESS);
    assert!((job["lat"].as_f64().expect("lat") - LAT).abs() < 1e-9);
    assert_eq!(job["customer_phone"], c.phone.as_str());
    assert_eq!(job["price_pkr"], 3000);
    let (status, _) = app
        .get(&format!("/api/v1/worker/jobs/{rid}"), Some(&w2.token))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(app.feed_ids(&w2).await.is_empty());

    // Live location while accepted.
    let (status, _) = post(
        &app,
        "/api/v1/worker/location",
        &w1,
        json!({"lat": 24.925, "lng": 67.091}),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let ev = expect_event(&mut cws, "worker.location").await;
    assert_eq!(ev["data"]["lat"], 24.925);
    let (_, loc) = app
        .get(
            &format!("/api/v1/requests/{rid}/worker-location"),
            Some(&c.token),
        )
        .await;
    assert_eq!(loc["lat"], 24.925);
    assert_eq!(loc["lng"], 67.091);

    // Start with the code (one wrong try first).
    let wrong = if code == "0000" { "1111" } else { "0000" };
    let (status, body) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/start"),
        &w1,
        json!({"start_code": wrong}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "INVALID_START_CODE");
    assert_eq!(body["error"]["attempts_left"], 4);
    let (status, job) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/start"),
        &w1,
        json!({"start_code": code}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{job}");
    assert_eq!(job["status"], "in_progress");
    assert!(job["started_at"].is_string());
    while expect_event(&mut cws, "request.status").await["data"]["status"] != "in_progress" {}

    let (status, job) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/complete"),
        &w1,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job["status"], "completed");
    let (_, loc) = app
        .get(
            &format!("/api/v1/requests/{rid}/worker-location"),
            Some(&c.token),
        )
        .await;
    assert!(loc.is_null(), "no location after the job");

    // Rate.
    let (status, body) = post(
        &app,
        &format!("/api/v1/requests/{rid}/rating"),
        &c,
        json!({"is_positive": true, "tags": ["late"]}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "negative tag on thumbs up: {body}"
    );
    let (status, req) = post(
        &app,
        &format!("/api/v1/requests/{rid}/rating"),
        &c,
        json!({"is_positive": true, "tags": ["on_time", "fair_price"], "comment": "Great"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{req}");
    assert_eq!(req["status"], "rated");
    assert_eq!(req["rating"]["tags"], json!(["on_time", "fair_price"]));
    assert!(
        req["start_code"].is_null(),
        "code hidden once the job is over"
    );

    let (_, profile) = app
        .get(&format!("/api/v1/workers/{}", w1.user_id), Some(&c.token))
        .await;
    assert_eq!(profile["thumbs_up"], 1);
    assert_eq!(profile["thumbs_down"], 0);
    assert_eq!(profile["jobs_completed"], 1);
    assert_eq!(profile["pct_positive"], 100.0);

    let (_, jobs) = app.get("/api/v1/worker/jobs", Some(&w1.token)).await;
    assert_eq!(jobs["month_earnings_pkr"], 3000);
    assert_eq!(jobs["month_jobs"], 1);
    assert_eq!(jobs["pct_positive"], 100.0);
    assert_eq!(jobs["items"][0]["rating"]["is_positive"], true);
    let (_, mine) = app.get("/api/v1/requests/mine", Some(&c.token)).await;
    assert_eq!(mine["items"][0]["accepted_price_pkr"], 3000);
    assert_eq!(mine["items"][0]["worker_name"], "Test Worker");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn every_blocked_transition_returns_409(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let w1 = app.worker("ac", north(LAT, 0.6), LNG, 3).await;
    let w2 = app.worker("ac", north(LAT, 1.1), LNG, 3).await;

    // open: cannot accept (no offers yet -> not receiving_offers), cannot rate.
    let (open, _) = app.create_request(&c, "ac", 3).await;
    let (_, o) = app.offer(&w1, &open, 3000, 30).await;
    let oid = o["id"].as_str().expect("id").to_string();
    app.call(
        Method::DELETE,
        &format!("/api/v1/worker/offers/{oid}"),
        Some(&w1.token),
        None,
    )
    .await;
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{open}/accept"),
            &c,
            json!({"offer_id": oid}),
        )
        .await,
        "accept withdrawn offer",
    );
    let (fresh, _) = app.create_request(&c, "ac", 3).await;
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{fresh}/accept"),
            &c,
            json!({"offer_id": oid}),
        )
        .await,
        "accept on open",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{fresh}/rating"),
            &c,
            json!({"is_positive": true}),
        )
        .await,
        "rate open",
    );

    // accepted
    let (rid, o1, o2) = setup(&app, &c, &w1, &w2).await;
    let (status, req) = post(
        &app,
        &format!("/api/v1/requests/{rid}/accept"),
        &c,
        json!({"offer_id": o1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let code = req["start_code"].as_str().expect("code").to_string();
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/accept"),
            &c,
            json!({"offer_id": o2}),
        )
        .await,
        "accept twice",
    );
    assert_409(app.offer(&w2, &rid, 2000, 20).await, "offer after accept");
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/complete"),
            &w1,
            json!({}),
        )
        .await,
        "complete before start",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/rating"),
            &c,
            json!({"is_positive": true}),
        )
        .await,
        "rate before complete",
    );

    // in_progress
    let (status, _) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/start"),
        &w1,
        json!({"start_code": code}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/start"),
            &w1,
            json!({"start_code": code}),
        )
        .await,
        "start twice",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/cancel"),
            &c,
            json!({}),
        )
        .await,
        "customer cancel in progress",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/cancel"),
            &w1,
            json!({}),
        )
        .await,
        "worker cancel in progress",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/rating"),
            &c,
            json!({"is_positive": true}),
        )
        .await,
        "rate in progress",
    );

    // completed
    post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/complete"),
        &w1,
        json!({}),
    )
    .await;
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/complete"),
            &w1,
            json!({}),
        )
        .await,
        "complete twice",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/cancel"),
            &c,
            json!({}),
        )
        .await,
        "cancel completed",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/start"),
            &w1,
            json!({"start_code": code}),
        )
        .await,
        "start completed",
    );

    // rated
    let (status, _) = post(
        &app,
        &format!("/api/v1/requests/{rid}/rating"),
        &c,
        json!({"is_positive": false, "tags": ["late"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/rating"),
            &c,
            json!({"is_positive": true}),
        )
        .await,
        "rate twice",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{rid}/cancel"),
            &c,
            json!({}),
        )
        .await,
        "cancel rated",
    );

    // cancelled (by customer after accept, and by worker after accept)
    let (r2, o21, _) = setup(&app, &c, &w2, &w1).await;
    post(
        &app,
        &format!("/api/v1/requests/{r2}/accept"),
        &c,
        json!({"offer_id": o21}),
    )
    .await;
    let (status, req) = post(
        &app,
        &format!("/api/v1/requests/{r2}/cancel"),
        &c,
        json!({}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "customer may cancel an accepted job"
    );
    assert_eq!(req["status"], "cancelled");
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{r2}/start"),
            &w2,
            json!({"start_code": "0000"}),
        )
        .await,
        "start cancelled",
    );
    assert_409(
        post(
            &app,
            &format!("/api/v1/worker/jobs/{r2}/cancel"),
            &w2,
            json!({}),
        )
        .await,
        "cancel twice",
    );

    let (r3, o31, _) = setup(&app, &c, &w1, &w2).await;
    post(
        &app,
        &format!("/api/v1/requests/{r3}/accept"),
        &c,
        json!({"offer_id": o31}),
    )
    .await;
    let (status, job) = post(
        &app,
        &format!("/api/v1/worker/jobs/{r3}/cancel"),
        &w1,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(job["status"], "cancelled");
    assert_409(
        post(
            &app,
            &format!("/api/v1/requests/{r3}/accept"),
            &c,
            json!({"offer_id": o31}),
        )
        .await,
        "accept cancelled",
    );
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn start_code_lockout_after_5_wrong_tries(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let w1 = app.worker("ac", north(LAT, 0.6), LNG, 3).await;
    let w2 = app.worker("ac", north(LAT, 1.1), LNG, 3).await;
    let (rid, o1, _) = setup(&app, &c, &w1, &w2).await;
    let (_, req) = post(
        &app,
        &format!("/api/v1/requests/{rid}/accept"),
        &c,
        json!({"offer_id": o1}),
    )
    .await;
    let code = req["start_code"].as_str().expect("code").to_string();
    let wrong = if code == "0000" { "1111" } else { "0000" };
    for left in (0..5).rev() {
        let (status, body) = post(
            &app,
            &format!("/api/v1/worker/jobs/{rid}/start"),
            &w1,
            json!({"start_code": wrong}),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["attempts_left"], left);
    }
    let (status, body) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/start"),
        &w1,
        json!({"start_code": code}),
    )
    .await;
    assert_eq!(status, StatusCode::LOCKED, "{body}");
    assert_eq!(body["error"]["code"], "LOCKED");
    // The other worker can't start it at all.
    let (status, _) = post(
        &app,
        &format!("/api/v1/worker/jobs/{rid}/start"),
        &w2,
        json!({"start_code": code}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
