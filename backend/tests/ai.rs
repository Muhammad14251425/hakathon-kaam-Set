mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;

fn turn(text: &str) -> Value {
    json!({ "text": text, "image_keys": [], "voice_key": null })
}

async fn intake(app: &common::TestApp, token: &str, body: Value) -> (StatusCode, Value) {
    app.post("/api/v1/ai/intake", Some(token), body).await
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn price_tier_endpoint(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let (status, t) = app
        .post(
            "/api/v1/ai/price-tier",
            Some(&c.token),
            json!({"complexity_level": 3}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        t,
        json!({"level": 3, "label": "Major repair", "price_min": 5000, "price_max": 10000,
               "currency": "PKR", "mode": "fixed_range",
               "disclaimer": "Indicative estimate only. The final price depends on the technician's inspection and is agreed with the customer in the app."})
    );
    let (_, t) = app
        .post(
            "/api/v1/ai/price-tier",
            Some(&c.token),
            json!({"complexity_level": 4}),
        )
        .await;
    assert_eq!(t["mode"], "request_quote");
    assert!(t["price_min"].is_null() && t["price_max"].is_null());
    let (status, _) = app
        .post(
            "/api/v1/ai/price-tier",
            Some(&c.token),
            json!({"complexity_level": 5}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = app
        .post(
            "/api/v1/ai/price-tier",
            None,
            json!({"complexity_level": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn not_cooling_asks_one_question_then_is_ready(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let first = "My AC is running but not cooling";
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [], "new_turn": turn(first), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "needs_clarification");
    let question = r["question"].as_str().expect("question").to_string();
    assert!(question.contains("outdoor unit"), "{question}");
    assert_eq!(r["quick_replies"].as_array().expect("replies").len(), 3);
    assert_eq!(r["suggest_image"], true);
    assert_eq!(r["accepts"], json!(["text", "voice", "image"]));
    assert!(r["transcript"].is_null());

    let (status, r) = intake(
        &app,
        &c.token,
        json!({
            "category_hint": "ac",
            "history": [
                {"role": "customer", "text": first, "media": []},
                {"role": "assistant", "text": question, "media": []}
            ],
            "new_turn": turn("Yes, it spins"),
            "clarification_rounds_used": 1
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "ready_for_confirmation");
    let p = &r["problem"];
    assert_eq!(p["category"], "ac");
    assert_eq!(p["issue_type"], "not_cooling");
    assert!(matches!(p["complexity_level"].as_u64(), Some(2 | 3)), "{p}");
    assert_eq!(p["safety_flag"], "none");
    assert!(p["possible_causes"].as_array().expect("causes").len() >= 2);
    assert_eq!(r["price_tier"]["level"], p["complexity_level"]);
    assert_eq!(r["price_tier"]["currency"], "PKR");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn replies_in_roman_urdu(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let (_, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [],
               "new_turn": turn("AC chal raha hai lekin thandak nahi de raha"), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(r["status"], "needs_clarification");
    assert!(
        r["question"]
            .as_str()
            .expect("q")
            .contains("bahar wale unit"),
        "{r}"
    );
    assert_eq!(r["quick_replies"][0], "Haan, ghoomta hai");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn burning_smell_is_safety_warning_level_4(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let (_, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [],
               "new_turn": turn("There is a burning smell and sparks from my AC"), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(
        r["status"], "ready_for_confirmation",
        "safety first, no question"
    );
    assert_eq!(r["problem"]["safety_flag"], "warning");
    assert!(r["problem"]["safety_note"]
        .as_str()
        .expect("note")
        .contains("power"));
    assert_eq!(r["problem"]["complexity_level"], 4);
    assert_eq!(r["price_tier"]["mode"], "request_quote");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn other_trade_and_unsupported(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    // "Fix my car" with the AC hint goes to our mechanic category rather than nowhere.
    let (_, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [], "new_turn": turn("Fix my car"), "clarification_rounds_used": 1}),
    )
    .await;
    assert_eq!(r["problem"]["category"], "mechanic", "{r}");

    let (_, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [], "new_turn": turn("my laptop screen is broken"), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(r["status"], "ready_for_confirmation");
    assert_eq!(r["problem"]["category"], "unsupported");
    assert_eq!(r["problem"]["complexity_level"], 4);
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn intake_validation(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let other = app.customer().await;
    let (status, body) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [], "new_turn": turn("  "), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "VALIDATION");
    let (status, _) = intake(
        &app,
        &c.token,
        json!({"category_hint": "spaceships", "history": [], "new_turn": turn("hi"), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let foreign = format!("image/{}/x.jpg", other.user_id);
    let (status, _) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [],
               "new_turn": {"text": null, "image_keys": [foreign], "voice_key": null}, "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [{"role": "customer", "text": "x", "media": [{"type": "image", "key": format!("image/{}/y.jpg", other.user_id)}]}],
               "new_turn": turn("hi"), "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "history keys are checked too"
    );
    let (status, _) = app
        .post(
            "/api/v1/ai/intake",
            None,
            json!({"history": [], "new_turn": turn("hi")}),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
