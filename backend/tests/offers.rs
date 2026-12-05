mod common;

use axum::http::{Method, StatusCode};
use common::{north, LAT, LNG};
use kaarigar::domain::scoring::best_match_score;
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn offers_crud_and_best_match(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let c = app.customer().await;
    let w1 = app.worker("ac", north(LAT, 0.5), LNG, 3).await;
    let w2 = app.worker("ac", north(LAT, 1.0), LNG, 3).await;
    let w3 = app.worker("ac", north(LAT, 2.0), LNG, 5).await;
    sqlx::query(
        "update worker_profiles set thumbs_up = 9, thumbs_down = 1 where user_id = $1::uuid",
    )
    .bind(&w3.user_id)
    .execute(&pool)
    .await
    .expect("ratings");
    let stranger = app.worker("ac", north(LAT, 20.0), LNG, 5).await;
    let (rid, _) = app.create_request(&c, "ac", 3).await;

    // Validation and dispatch checks.
    let (status, _) = app.offer(&w1, &rid, 50, 30).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = app.offer(&w1, &rid, 3000, 3).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = app.offer(&stranger, &rid, 3000, 30).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "only notified workers can offer"
    );
    let (status, _) = app.offer(&c, &rid, 3000, 30).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "customer has no worker profile"
    );

    let (status, o1) = app.offer(&w1, &rid, 3000, 30).await;
    assert_eq!(status, StatusCode::CREATED, "{o1}");
    assert_eq!(o1["status"], "active");
    assert_eq!(o1["price_pkr"], 3000);
    let (status, body) = app.offer(&w1, &rid, 2900, 30).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "CONFLICT");
    let (_, o2) = app.offer(&w2, &rid, 2500, 60).await;
    let (_, o3) = app.offer(&w3, &rid, 4000, 15).await;

    let (_, req) = app
        .get(&format!("/api/v1/requests/{rid}"), Some(&c.token))
        .await;
    assert_eq!(req["status"], "receiving_offers");
    let offers = req["offers"].as_array().expect("offers");
    assert_eq!(offers.len(), 3);
    let s1 = best_match_score(0, 0, 3000, 3500, 30);
    let s2 = best_match_score(0, 0, 2500, 3500, 60);
    let s3 = best_match_score(9, 1, 4000, 3500, 15);
    assert!(s3 > s1 && s1 > s2);
    let ids: Vec<&str> = offers
        .iter()
        .map(|o| o["id"].as_str().expect("id"))
        .collect();
    assert_eq!(
        ids,
        [
            o3["id"].as_str().expect("id"),
            o1["id"].as_str().expect("id"),
            o2["id"].as_str().expect("id")
        ]
    );
    assert_eq!(offers[0]["best_match_score"], s3);
    assert_eq!(offers[0]["is_best_match"], true);
    assert_eq!(
        offers.iter().filter(|o| o["is_best_match"] == true).count(),
        1
    );
    assert_eq!(offers[0]["worker"]["pct_positive"], 90.0);
    assert_eq!(offers[0]["worker"]["thumbs_up"], 9);
    assert_eq!(offers[0]["distance_km"], 2.0);
    assert!(offers[1]["worker"]["pct_positive"].is_null());

    // The feed shows my offer.
    let (_, feed) = app.get("/api/v1/worker/feed", Some(&w1.token)).await;
    assert_eq!(feed["items"][0]["my_offer"]["id"], o1["id"]);

    // Edit: only my own offer.
    let o1_id = o1["id"].as_str().expect("id");
    let (status, _) = app
        .call(
            Method::PUT,
            &format!("/api/v1/worker/offers/{o1_id}"),
            Some(&w2.token),
            Some(json!({"price_pkr": 100, "eta_minutes": 5})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = app
        .call(
            Method::PUT,
            &format!("/api/v1/worker/offers/{o1_id}"),
            Some(&w1.token),
            Some(json!({"price_pkr": 2000, "eta_minutes": 15})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["price_pkr"], 2000);

    // Withdraw, then the list drops it; offering again re-activates it.
    let o2_id = o2["id"].as_str().expect("id");
    let (status, _) = app
        .call(
            Method::DELETE,
            &format!("/api/v1/worker/offers/{o2_id}"),
            Some(&w2.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = app
        .call(
            Method::DELETE,
            &format!("/api/v1/worker/offers/{o2_id}"),
            Some(&w2.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "INVALID_STATE");
    let (_, req) = app
        .get(&format!("/api/v1/requests/{rid}"), Some(&c.token))
        .await;
    assert_eq!(req["offers"].as_array().expect("offers").len(), 2);
    let (status, again) = app.offer(&w2, &rid, 2600, 30).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(again["id"], o2["id"], "same offer row re-activated");

    let (_, mine) = app.get("/api/v1/requests/mine", Some(&c.token)).await;
    assert_eq!(mine["items"][0]["offer_count"], 3);

    // After cancel, offers can no longer change.
    app.post(
        &format!("/api/v1/requests/{rid}/cancel"),
        Some(&c.token),
        json!({}),
    )
    .await;
    let (status, body) = app
        .call(
            Method::PUT,
            &format!("/api/v1/worker/offers/{o1_id}"),
            Some(&w1.token),
            Some(json!({"price_pkr": 2100, "eta_minutes": 15})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "INVALID_STATE");
}
