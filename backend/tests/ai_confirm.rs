mod common;

use axum::http::StatusCode;
use common::{north, LAT, LNG};
use kaarigar::domain::scoring::best_match_score;
use serde_json::{json, Value};
use sqlx::PgPool;

/// Run the mock intake to a ready problem for `text` (two turns).
async fn ready_problem(app: &common::TestApp, token: &str, text: &str) -> Value {
    let (_, r) = app
        .post(
            "/api/v1/ai/intake",
            Some(token),
            json!({"category_hint": "ac", "history": [{"role": "customer", "text": text, "media": []}],
                   "new_turn": {"text": "Yes, it spins", "image_keys": [], "voice_key": null},
                   "clarification_rounds_used": 1}),
        )
        .await;
    assert_eq!(r["status"], "ready_for_confirmation", "{r}");
    r["problem"].clone()
}

async fn confirm(app: &common::TestApp, token: &str, body: Value) -> (StatusCode, Value) {
    app.post("/api/v1/ai/confirm", Some(token), body).await
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn agree_edit_and_dispute(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let problem = ready_problem(&app, &c.token, "My AC is running but not cooling").await;
    assert_eq!(problem["complexity_level"], 2);

    let (status, r) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "agree", "edited_text": null, "customer_note": null}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "confirmed");
    assert_eq!(r["final_problem"], problem);
    assert_eq!(r["price_tier"]["level"], 2);

    // A tampered problem is normalised: a safety warning always means level 4.
    let mut tampered = problem.clone();
    tampered["safety_flag"] = json!("warning");
    tampered["complexity_level"] = json!(1);
    let (_, r) = confirm(
        &app,
        &c.token,
        json!({"problem": tampered, "customer_action": "agree", "edited_text": null, "customer_note": null}),
    )
    .await;
    assert_eq!(r["final_problem"]["complexity_level"], 4);
    assert_eq!(r["price_tier"]["mode"], "request_quote");

    // Edit regenerates the statement.
    let edit = "The AC blows warm air since yesterday. The outdoor fan is spinning.";
    let (status, r) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "edit", "edited_text": edit, "customer_note": null}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "ready_for_confirmation");
    assert_eq!(r["problem"]["problem_statement"], edit);
    assert!(r["price_tier"].is_object());
    let (status, _) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "edit", "edited_text": "  ", "customer_note": null}),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Disputes are re-assessed, not just flipped.
    let (_, r) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "disagree_level", "edited_text": null,
               "customer_note": "This is too expensive"}),
    )
    .await;
    assert_eq!(r["status"], "ready_for_confirmation");
    assert_eq!(r["problem"]["complexity_level"], 2, "kept");
    assert!(r["explanation"]
        .as_str()
        .expect("explanation")
        .contains("quote their own price"));

    let (_, r) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "disagree_level", "edited_text": null,
               "customer_note": "It's just the filter, it is very dirty"}),
    )
    .await;
    assert_eq!(r["problem"]["complexity_level"], 1, "lowered with a reason");
    assert_eq!(r["price_tier"]["level"], 1);
    assert!(r["explanation"]
        .as_str()
        .expect("explanation")
        .contains("lowered"));
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn ai_request_end_to_end(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let w = app.worker("ac", north(LAT, 0.6), LNG, 3).await;
    let problem = ready_problem(&app, &c.token, "My AC is running but not cooling").await;
    let (_, confirmed) = confirm(
        &app,
        &c.token,
        json!({"problem": problem, "customer_action": "agree", "edited_text": null, "customer_note": null}),
    )
    .await;
    let mut intake =
        json!({"problem": confirmed["final_problem"], "price_tier": confirmed["price_tier"]});
    // The client can't change the price: the tier is recomputed from the level.
    intake["price_tier"]["price_min"] = json!(1);

    let mut body = common::request_body("ac", 3);
    body["description"] = json!(null);
    body.as_object_mut().expect("obj").remove("ai_estimate");
    body["ai_intake"] = intake.clone();
    let (status, req) = app
        .post("/api/v1/requests", Some(&c.token), body.clone())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{req}");
    assert_eq!(req["description"], confirmed["final_problem"]["title"]);
    assert_eq!(req["ai_intake"]["problem"]["category"], "ac");
    assert_eq!(req["ai_intake"]["price_tier"]["price_min"], 1500);
    assert!(req["ai_estimate"].is_null());
    let rid = req["id"].as_str().expect("id").to_string();

    // Workers see the AI intake, still without location or address.
    let (_, feed) = app.get("/api/v1/worker/feed", Some(&w.token)).await;
    let item = &feed["items"][0];
    assert_eq!(item["id"], rid.as_str());
    assert_eq!(item["ai_intake"]["problem"]["issue_type"], "not_cooling");
    let mut keys = Vec::new();
    common::all_keys(&feed, &mut keys);
    assert!(!keys
        .iter()
        .any(|k| k == "lat" || k == "lng" || k == "address_text"));

    // Scoring uses the tier midpoint (level 2: 1500-2500 -> 2000).
    let (_, offer) = app.offer(&w, &rid, 2200, 30).await;
    let (_, req) = app
        .get(&format!("/api/v1/requests/{rid}"), Some(&c.token))
        .await;
    assert_eq!(req["offers"][0]["id"], offer["id"]);
    assert_eq!(
        req["offers"][0]["best_match_score"],
        best_match_score(0, 0, 2200, 2000, 30)
    );

    // trade_slug must match the problem's category; unsupported problems can't be posted.
    let mut wrong = body.clone();
    wrong["trade_slug"] = json!("plumber");
    let (status, r) = app.post("/api/v1/requests", Some(&c.token), wrong).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    let mut unsupported = body.clone();
    unsupported["ai_intake"]["problem"]["category"] = json!("unsupported");
    let (status, _) = app
        .post("/api/v1/requests", Some(&c.token), unsupported)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Manual requests have ai_intake null.
    let (_, manual) = app.create_request(&c, "ac", 1).await;
    assert!(manual["ai_intake"].is_null());
}
