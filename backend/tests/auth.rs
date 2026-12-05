mod common;

use axum::http::{Method, StatusCode};
use chrono::{Duration, Utc};
use kaarigar::auth::otp::hash_code;
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn otp_request_validates_phone(pool: PgPool) {
    let app = common::app(pool).await;
    let (status, body) = app
        .post("/api/v1/auth/otp/request", None, json!({"phone": "12345"}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "INVALID_PHONE");

    let (status, body) = app
        .post("/api/v1/auth/otp/request", None, json!({"nope": 1}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "VALIDATION");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn otp_rate_limit_is_3_per_10_minutes(pool: PgPool) {
    let app = common::app(pool).await;
    let phone = common::random_phone();
    // Local format and E.164 count against the same number.
    let local = format!("0{}", &phone[3..]);
    for p in [&phone, &local, &phone] {
        let (status, body) = app
            .post("/api/v1/auth/otp/request", None, json!({ "phone": p }))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["sent"], true);
        assert_eq!(body["expires_in"], 300);
    }
    let (status, body) = app
        .post("/api/v1/auth/otp/request", None, json!({ "phone": phone }))
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["error"]["code"], "RATE_LIMITED");

    // Other numbers are unaffected.
    let (status, _) = app
        .post(
            "/api/v1/auth/otp/request",
            None,
            json!({ "phone": common::random_phone() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn verify_with_real_code_and_wrong_codes(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let phone = common::random_phone();
    let (status, _) = app
        .post("/api/v1/auth/otp/request", None, json!({ "phone": phone }))
        .await;
    assert_eq!(status, StatusCode::OK);
    // Replace the random code with a known one (the real code is only logged).
    let hash = hash_code(&app.state.cfg.jwt_secret, &phone, "424242");
    sqlx::query("update otp_codes set code_hash = $2, expires_at = $3 where phone = $1")
        .bind(&phone)
        .bind(&hash)
        .bind(Utc::now() + Duration::minutes(5))
        .execute(&pool)
        .await
        .expect("update");

    let (status, body) = app
        .post(
            "/api/v1/auth/otp/verify",
            None,
            json!({"phone": phone, "code": "111111"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "INVALID_OTP");

    let (status, body) = app
        .post(
            "/api/v1/auth/otp/verify",
            None,
            json!({"phone": phone, "code": "424242"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["user"]["phone"], phone.as_str());
    assert_eq!(body["roles"], json!(["customer"]));
    assert!(body["user"]["name"].is_null());

    // A used code cannot be reused.
    let (status, _) = app
        .post(
            "/api/v1/auth/otp/verify",
            None,
            json!({"phone": phone, "code": "424242"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn too_many_wrong_codes_blocks_the_code(pool: PgPool) {
    let app = common::app(pool.clone()).await;
    let phone = common::random_phone();
    app.post("/api/v1/auth/otp/request", None, json!({ "phone": phone }))
        .await;
    let hash = hash_code(&app.state.cfg.jwt_secret, &phone, "424242");
    sqlx::query("update otp_codes set code_hash = $2 where phone = $1")
        .bind(&phone)
        .bind(&hash)
        .execute(&pool)
        .await
        .expect("update");
    for _ in 0..5 {
        let (status, _) = app
            .post(
                "/api/v1/auth/otp/verify",
                None,
                json!({"phone": phone, "code": "000000"}),
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _) = app
        .post(
            "/api/v1/auth/otp/verify",
            None,
            json!({"phone": phone, "code": "424242"}),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "locked after 5 wrong tries"
    );
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn dev_code_login_same_user_and_me(pool: PgPool) {
    let app = common::app(pool).await;
    let phone = common::random_phone();
    let a = app.login(&phone).await;
    let local = format!("0{}", &phone[3..]);
    let b = app.login(&local).await;
    assert_eq!(a.user_id, b.user_id, "one phone = one user");

    let (status, body) = app.get("/api/v1/me", Some(&a.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["user"]["id"], a.user_id.as_str());
    assert_eq!(body["roles"], json!(["customer"]));
    assert!(body["worker_profile"].is_null());

    let (status, body) = app
        .call(
            Method::PATCH,
            "/api/v1/me",
            Some(&a.token),
            Some(json!({"name": "  Ayesha Khan "})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "Ayesha Khan");

    let (status, body) = app.get("/api/v1/me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "UNAUTHORIZED");
    let (status, _) = app.get("/api/v1/me", Some("garbage")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn refresh_rotates_and_logout_revokes(pool: PgPool) {
    let app = common::app(pool).await;
    let s = app.customer().await;

    let (status, body) = app
        .post(
            "/api/v1/auth/refresh",
            None,
            json!({"refresh_token": s.refresh}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let new_refresh = body["refresh_token"].as_str().expect("refresh").to_string();
    let new_access = body["access_token"].as_str().expect("access").to_string();
    assert_ne!(new_refresh, s.refresh);
    let (status, _) = app.get("/api/v1/me", Some(&new_access)).await;
    assert_eq!(status, StatusCode::OK);

    // The old refresh token was revoked by rotation.
    let (status, body) = app
        .post(
            "/api/v1/auth/refresh",
            None,
            json!({"refresh_token": s.refresh}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "UNAUTHORIZED");

    let (status, _) = app
        .post(
            "/api/v1/auth/logout",
            None,
            json!({"refresh_token": new_refresh}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = app
        .post(
            "/api/v1/auth/refresh",
            None,
            json!({"refresh_token": new_refresh}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = app
        .post(
            "/api/v1/auth/refresh",
            None,
            json!({"refresh_token": "not-a-token"}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn worker_onboarding_adds_role(pool: PgPool) {
    let app = common::app(pool).await;
    let s = app.customer().await;

    // Worker-only endpoints are forbidden before onboarding.
    let (status, body) = app
        .call(
            Method::PATCH,
            "/api/v1/worker/status",
            Some(&s.token),
            Some(json!({"is_online": true})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "FORBIDDEN");
    let (status, _) = app
        .post(
            "/api/v1/me/push-token",
            Some(&s.token),
            json!({"role": "worker", "expo_push_token": "ExponentPushToken[x]"}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Bad radius / trade are rejected.
    let base = json!({"trade_slug": "ac", "base_lat": 24.92, "base_lng": 67.09,
        "base_area_name": "Gulshan-e-Iqbal, Block 13", "work_radius_km": 2});
    let (status, body) = app
        .post("/api/v1/worker/profile", Some(&s.token), base)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "VALIDATION");

    let (status, body) = app
        .post(
            "/api/v1/worker/profile",
            Some(&s.token),
            json!({"trade_slug": "ac", "name": "Imran Ali", "cnic": "42101-1234567-1",
                "experience_years": 8, "base_lat": 24.92, "base_lng": 67.09,
                "base_area_name": "Gulshan-e-Iqbal, Block 13", "work_radius_km": 3}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["trade_slug"], "ac");
    assert_eq!(body["trade_name"], "AC technician");
    assert_eq!(body["work_radius_km"], 3);
    assert_eq!(body["is_online"], false);
    assert!(body["pct_positive"].is_null());
    assert!((body["base_lat"].as_f64().expect("lat") - 24.92).abs() < 1e-9);

    let (status, body) = app.get("/api/v1/me", Some(&s.token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["roles"], json!(["customer", "worker"]));
    assert_eq!(body["user"]["name"], "Imran Ali");
    assert_eq!(body["worker_profile"]["experience_years"], 8);

    let (status, body) = app
        .call(
            Method::PATCH,
            "/api/v1/worker/status",
            Some(&s.token),
            Some(json!({"is_online": true, "lat": 24.93, "lng": 67.1})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["is_online"], true);

    let (status, _) = app
        .post(
            "/api/v1/worker/location",
            Some(&s.token),
            json!({"lat": 24.931, "lng": 67.101}),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for role in ["worker", "customer"] {
        let (status, _) = app
            .post(
                "/api/v1/me/push-token",
                Some(&s.token),
                json!({"role": role, "expo_push_token": "ExponentPushToken[abc]"}),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}
