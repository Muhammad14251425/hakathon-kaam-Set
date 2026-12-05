mod common;

use std::time::Duration;

use axum::http::StatusCode;
use common::{north, LAT, LNG};
use futures::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sqlx::PgPool;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(addr: std::net::SocketAddr, token: &str) -> Ws {
    let (ws, _) = connect_async(format!("ws://{addr}/api/v1/ws?token={token}"))
        .await
        .expect("ws connect");
    ws
}

/// Wait for the next event of the given type (skipping others).
async fn expect_event(ws: &mut Ws, kind: &str) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let msg = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {kind}"))
            .expect("stream open")
            .expect("ws message");
        if let Message::Text(t) = msg {
            let v: Value = serde_json::from_str(t.as_str()).expect("json");
            if v["type"] == kind {
                return v;
            }
        }
    }
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn customer_and_worker_see_events_live(pool: PgPool) {
    let app = common::app(pool).await;
    let addr = app.serve().await;
    let c = app.customer().await;
    let w = app.worker("ac", north(LAT, 0.7), LNG, 3).await;

    let mut cws = connect(addr, &c.token).await;
    let mut wws = connect(addr, &w.token).await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    // ping / pong
    cws.send(Message::Text(r#"{"type":"ping"}"#.into()))
        .await
        .expect("send");
    let pong = expect_event(&mut cws, "pong").await;
    assert_eq!(pong, json!({"type": "pong"}));

    // Worker gets request.new, privacy-filtered.
    let (rid, _) = app.create_request(&c, "ac", 1).await;
    let ev = expect_event(&mut wws, "request.new").await;
    assert_eq!(ev["data"]["id"], rid.as_str());
    assert_eq!(ev["data"]["distance_km"], 0.7);
    let mut keys = Vec::new();
    common::all_keys(&ev, &mut keys);
    assert!(!keys
        .iter()
        .any(|k| k == "lat" || k == "lng" || k == "address_text"));

    // Customer gets the offer live, and the status change.
    let (status, offer) = app.offer(&w, &rid, 3200, 30).await;
    assert_eq!(status, StatusCode::CREATED);
    let ev = expect_event(&mut cws, "offer.new").await;
    assert_eq!(ev["data"]["id"], offer["id"]);
    assert_eq!(ev["data"]["is_best_match"], true);
    assert_eq!(ev["data"]["worker"]["name"], "Test Worker");

    let oid = offer["id"].as_str().expect("id");
    app.call(
        axum::http::Method::PUT,
        &format!("/api/v1/worker/offers/{oid}"),
        Some(&w.token),
        Some(json!({"price_pkr": 3000, "eta_minutes": 20})),
    )
    .await;
    let ev = expect_event(&mut cws, "offer.updated").await;
    assert_eq!(ev["data"]["price_pkr"], 3000);

    app.call(
        axum::http::Method::DELETE,
        &format!("/api/v1/worker/offers/{oid}"),
        Some(&w.token),
        None,
    )
    .await;
    let ev = expect_event(&mut cws, "offer.withdrawn").await;
    assert_eq!(ev["data"]["offer_id"], oid);

    // Cancel reaches the notified worker.
    app.post(
        &format!("/api/v1/requests/{rid}/cancel"),
        Some(&c.token),
        json!({}),
    )
    .await;
    let ev = expect_event(&mut wws, "request.cancelled").await;
    assert_eq!(ev["data"]["request_id"], rid.as_str());
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn ws_rejects_bad_token(pool: PgPool) {
    let app = common::app(pool).await;
    let addr = app.serve().await;
    let err = connect_async(format!("ws://{addr}/api/v1/ws?token=nope"))
        .await
        .expect_err("must fail");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(res) => {
            assert_eq!(res.status().as_u16(), 401)
        }
        other => panic!("unexpected error {other:?}"),
    }
}
