mod common;

use axum::http::StatusCode;
use sqlx::PgPool;

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn health_and_trades(pool: PgPool) {
    let app = common::app(pool).await;
    let (status, body) = app.get("/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    let (status, body) = app.get("/api/v1/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");

    let (status, body) = app.get("/api/v1/trades", None).await;
    assert_eq!(status, StatusCode::OK);
    let slugs: Vec<&str> = body
        .as_array()
        .expect("array")
        .iter()
        .filter_map(|t| t["slug"].as_str())
        .collect();
    assert_eq!(
        slugs,
        [
            "ac",
            "plumber",
            "electrician",
            "mechanic",
            "carpenter",
            "painter"
        ]
    );
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn unknown_route_is_404(pool: PgPool) {
    let app = common::app(pool).await;
    let (status, _) = app.get("/api/v1/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn seed_is_idempotent_and_demo_workers_match(pool: PgPool) {
    kaarigar::db::seed::seed_demo(&pool).await.expect("seed");
    kaarigar::db::seed::seed_demo(&pool)
        .await
        .expect("seed again");
    let workers: i64 = sqlx::query_scalar("select count(*) from worker_profiles")
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(workers, 12);
    let app = common::app(pool).await;
    let customer = app.login(kaarigar::db::seed::DEMO_CUSTOMER.0).await;
    let (_, body) = app
        .get(
            "/api/v1/requests/preview-count?trade_slug=ac&lat=24.92&lng=67.09",
            Some(&customer.token),
        )
        .await;
    assert!(body["counts"]["5"].as_i64().expect("count") >= 1, "{body}");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn openapi_and_swagger_are_served(pool: PgPool) {
    let app = common::app(pool).await;
    let (status, body) = app.get("/api-docs/openapi.json", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["paths"]["/api/v1/requests/{id}/accept"].is_object());
    assert!(body["components"]["schemas"]["FeedItem"].is_object());
    for path in ["/docs", "/docs/"] {
        let (status, body) = app.get(path, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body
            .as_str()
            .expect("html")
            .contains("/api-docs/openapi.json"));
    }
}
