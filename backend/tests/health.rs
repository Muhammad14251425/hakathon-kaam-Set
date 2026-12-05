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
