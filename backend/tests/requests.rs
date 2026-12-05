mod common;

use axum::http::StatusCode;
use common::{north, ADDRESS, LAT, LNG};
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn matching_respects_trade_online_and_both_radii(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let customer = app.customer().await;

    let near = app.worker("ac", north(LAT, 0.8), LNG, 3).await; // 0.8 km, radius 3: yes
    let far = app.worker("ac", north(LAT, 4.0), LNG, 3).await; // 4 km, radius 3: never
    let mid = app.worker("ac", north(LAT, 2.5), LNG, 5).await; // 2.5 km: only at 3 km+
    let plumber = app.worker("plumber", north(LAT, 0.5), LNG, 5).await; // wrong trade
    let offline = app.worker("ac", north(LAT, 0.5), LNG, 5).await;
    sqlx::query("update worker_profiles set is_online = false where user_id = $1::uuid")
        .bind(&offline.user_id)
        .execute(&pool)
        .await
        .expect("offline");
    let stale = app.worker("ac", north(LAT, 0.5), LNG, 5).await;
    sqlx::query(
        "update worker_profiles set last_seen_at = now() - interval '11 minutes' where user_id = $1::uuid",
    )
    .bind(&stale.user_id)
    .execute(&pool)
    .await
    .expect("stale");
    let small_radius = app.worker("ac", north(LAT, 1.5), LNG, 1).await; // 1.5 km, radius 1: never

    // The customer is also an AC worker right there: never matched to their own request.
    app.post(
        "/api/v1/worker/profile",
        Some(&customer.token),
        json!({"trade_slug": "ac", "base_lat": LAT, "base_lng": LNG,
               "base_area_name": "Home", "work_radius_km": 5}),
    )
    .await;
    app.call(
        axum::http::Method::PATCH,
        "/api/v1/worker/status",
        Some(&customer.token),
        Some(json!({"is_online": true})),
    )
    .await;

    // Preview counts per radius.
    let (status, body) = app
        .get(
            &format!("/api/v1/requests/preview-count?trade_slug=ac&lat={LAT}&lng={LNG}"),
            Some(&customer.token),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["counts"], json!({"1": 1, "3": 2, "5": 2}));
    for w in body["workers"].as_array().expect("workers") {
        let lat = w["lat"].as_f64().expect("lat");
        assert_eq!(
            (lat * 1000.0).round() / 1000.0,
            lat,
            "rounded to 3 decimals"
        );
    }

    // 1 km request: only the near worker.
    let (r1, body) = app.create_request(&customer, "ac", 1).await;
    assert_eq!(body["dispatched_count"], 1);
    assert_eq!(body["status"], "open");
    assert!(app.feed_ids(&near).await.contains(&r1));
    for w in [&far, &mid, &plumber, &offline, &stale, &small_radius] {
        assert!(!app.feed_ids(w).await.contains(&r1));
    }

    // 3 km request: near + mid; the 4 km worker with a 3 km radius still gets nothing.
    let (r3, body) = app.create_request(&customer, "ac", 3).await;
    assert_eq!(body["dispatched_count"], 2);
    assert!(app.feed_ids(&mid).await.contains(&r3));
    assert!(!app.feed_ids(&far).await.contains(&r3));

    let (_, body) = app.create_request(&customer, "ac", 5).await;
    assert_eq!(
        body["dispatched_count"], 2,
        "far worker's own 3 km radius excludes 4 km"
    );

    let dispatched: i64 =
        sqlx::query_scalar("select count(*) from request_dispatches where request_id = $1::uuid")
            .bind(&r1)
            .fetch_one(&pool)
            .await
            .expect("count");
    assert_eq!(dispatched, 1, "every notified worker is recorded");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn worker_feed_never_leaks_location_or_address(pool: PgPool) {
    let app = common::app(pool).await;
    let customer = app.customer().await;
    let worker = app.worker("ac", north(LAT, 1.234), LNG, 3).await;
    let (id, _) = app.create_request(&customer, "ac", 3).await;

    let (status, body) = app.get("/api/v1/worker/feed", Some(&worker.token)).await;
    assert_eq!(status, StatusCode::OK);
    let item = &body["items"][0];
    assert_eq!(item["id"], id.as_str());
    assert_eq!(item["area_name"], "Gulshan-e-Iqbal, Block 13");
    assert_eq!(item["distance_km"], 1.2, "rounded to 0.1 km");
    assert_eq!(item["ai_estimate"]["price_min_pkr"], 2500);
    assert!(item["my_offer"].is_null());

    let mut keys = Vec::new();
    common::all_keys(&body, &mut keys);
    for forbidden in [
        "lat",
        "lng",
        "latitude",
        "longitude",
        "location",
        "address_text",
        "address",
    ] {
        assert!(
            !keys.iter().any(|k| k == forbidden),
            "feed leaks `{forbidden}`"
        );
    }
    let text = body.to_string();
    assert!(!text.contains(ADDRESS), "feed leaks the address");
    assert!(!text.contains("Street 4"), "feed leaks the address");
    assert!(!text.contains(&LNG.to_string()), "feed leaks coordinates");
    assert!(!text.contains("24.92"), "feed leaks coordinates");

    // The customer view is owner-only.
    let (status, _) = app
        .get(&format!("/api/v1/requests/{id}"), Some(&worker.token))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = app
        .get(&format!("/api/v1/requests/{id}"), Some(&customer.token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["address_text"], ADDRESS);
    assert!(body["start_code"].is_null());
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn create_request_validation(pool: PgPool) {
    let app = common::app(pool).await;
    let customer = app.customer().await;
    let other = app.customer().await;

    let mut b = common::request_body("ac", 1);
    b["description"] = json!(null);
    let (status, body) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "needs voice, media or text"
    );
    assert_eq!(body["error"]["code"], "VALIDATION");

    let mut b = common::request_body("ac", 2);
    b["search_radius_km"] = json!(2);
    let (status, _) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut b = common::request_body("ac", 1);
    b["when_slot"] = json!("someday");
    let (status, _) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let mut b = common::request_body("nope", 1);
    b["trade_slug"] = json!("nope");
    let (status, _) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Someone else's upload key is rejected.
    let (_, presign) = app
        .post(
            "/api/v1/uploads/presign",
            Some(&other.token),
            json!({"kind": "voice", "content_type": "audio/m4a"}),
        )
        .await;
    let mut b = common::request_body("ac", 1);
    b["voice_key"] = presign["key"].clone();
    let (status, _) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Own voice key, no text: OK, and the response has a presigned URL, not the key.
    let (_, presign) = app
        .post(
            "/api/v1/uploads/presign",
            Some(&customer.token),
            json!({"kind": "voice", "content_type": "audio/m4a"}),
        )
        .await;
    let mut b = common::request_body("ac", 1);
    b["description"] = json!(null);
    b["voice_key"] = presign["key"].clone();
    let (status, body) = app.post("/api/v1/requests", Some(&customer.token), b).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let url = body["voice_url"].as_str().expect("voice_url");
    assert!(url.starts_with("http://localhost:9000/kaarigar-media/voice/"));
    assert!(url.contains("X-Amz-Signature"));
    assert!(body.get("voice_key").is_none());
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn presign_and_estimate(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let (status, body) = app
        .post(
            "/api/v1/uploads/presign",
            Some(&c.token),
            json!({"kind": "image", "content_type": "image/jpeg"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let key = body["key"].as_str().expect("key");
    assert!(key.starts_with(&format!("image/{}/", c.user_id)) && key.ends_with(".jpg"));
    assert!(body["upload_url"]
        .as_str()
        .expect("url")
        .contains("X-Amz-Signature"));
    assert_eq!(body["expires_in"], 900);

    let (status, _) = app
        .post(
            "/api/v1/uploads/presign",
            Some(&c.token),
            json!({"kind": "voice", "content_type": "image/jpeg"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = app
        .post(
            "/api/v1/uploads/presign",
            None,
            json!({"kind": "voice", "content_type": "audio/m4a"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = app
        .post(
            "/api/v1/estimates",
            Some(&c.token),
            json!({"media_keys": []}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["trade_slug"], "ac");
    assert_eq!(body["price_min_pkr"], 2500);
    assert_eq!(body["price_max_pkr"], 4500);
    let (_, body) = app
        .post(
            "/api/v1/estimates",
            Some(&c.token),
            json!({"trade_hint": "mechanic", "media_keys": []}),
        )
        .await;
    assert_eq!(body["trade_slug"], "mechanic");
    assert_eq!(body["duration_text"], "1 to 3 hrs");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn my_requests_paginate(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(app.create_request(&c, "plumber", 1).await.0);
    }
    let (status, page1) = app
        .get("/api/v1/requests/mine?limit=2", Some(&c.token))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page1["items"].as_array().expect("items").len(), 2);
    assert_eq!(page1["items"][0]["id"], ids[2].as_str(), "newest first");
    assert_eq!(page1["items"][0]["offer_count"], 0);
    assert_eq!(page1["items"][0]["trade_name"], "Plumber");
    let cursor = page1["next_cursor"].as_str().expect("cursor");
    let (_, page2) = app
        .get(
            &format!("/api/v1/requests/mine?limit=2&cursor={cursor}"),
            Some(&c.token),
        )
        .await;
    assert_eq!(page2["items"].as_array().expect("items").len(), 1);
    assert_eq!(page2["items"][0]["id"], ids[0].as_str());
    assert!(page2["next_cursor"].is_null());

    let (status, body) = app
        .get("/api/v1/requests/mine?cursor=garbage", Some(&c.token))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // Other users see none of them.
    let other = app.customer().await;
    let (_, body) = app.get("/api/v1/requests/mine", Some(&other.token)).await;
    assert_eq!(body["items"], json!([]));
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn cancel_and_skip(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let w = app.worker("ac", north(LAT, 0.5), LNG, 3).await;
    let (a, _) = app.create_request(&c, "ac", 1).await;
    let (b, _) = app.create_request(&c, "ac", 1).await;
    assert_eq!(app.feed_ids(&w).await.len(), 2);

    let (status, _) = app
        .post(
            &format!("/api/v1/worker/requests/{a}/skip"),
            Some(&w.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(app.feed_ids(&w).await, vec![b.clone()]);

    // Only the owner can cancel.
    let (status, _) = app
        .post(
            &format!("/api/v1/requests/{b}/cancel"),
            Some(&w.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = app
        .post(
            &format!("/api/v1/requests/{b}/cancel"),
            Some(&c.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "cancelled");
    assert!(app.feed_ids(&w).await.is_empty());

    let (status, body) = app
        .post(
            &format!("/api/v1/requests/{b}/cancel"),
            Some(&c.token),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "INVALID_STATE");
}
