mod common;

use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::PgPool;

async fn intake(app: &common::TestApp, token: &str, body: Value) -> (StatusCode, Value) {
    app.post("/api/v1/ai/intake", Some(token), body).await
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn roman_urdu_voice_is_transcribed_and_answered_in_roman_urdu(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let said = "AC chal raha hai lekin thandak nahi de raha";
    let key = app
        .upload(&c, "voice", "audio/m4a", common::voice_saying(said))
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": null, "history": [],
               "new_turn": {"text": null, "image_keys": [], "voice_key": key}, "clarification_rounds_used": 0}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["transcript"], said, "the customer sees what was heard");
    assert_eq!(r["status"], "needs_clarification");
    assert!(
        r["question"]
            .as_str()
            .expect("q")
            .contains("bahar wale unit"),
        "{r}"
    );
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn unintelligible_audio_asks_to_record_again(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let key = app.upload(&c, "voice", "audio/m4a", vec![0u8; 1000]).await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": null, "image_keys": [], "voice_key": key}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "needs_clarification");
    assert!(
        r["question"].as_str().expect("q").contains("record again"),
        "{r}"
    );
    assert_eq!(r["transcript"], "");
    assert_eq!(r["accepts"], json!(["voice", "text"]));
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn audio_limits_and_types(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let long = app
        .upload(
            &c,
            "voice",
            "audio/wav",
            kaarigar::ai::media::silent_wav(70),
        )
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": null, "image_keys": [], "voice_key": long}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{r}");
    assert_eq!(r["error"]["code"], "VALIDATION");
    assert!(r["error"]["message"].as_str().expect("m").contains("60 s"));

    let webm = app.upload(&c, "voice", "audio/webm", vec![1u8; 5000]).await;
    let (status, _) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": null, "image_keys": [], "voice_key": webm}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let missing = format!("voice/{}/never-uploaded.m4a", c.user_id);
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": null, "image_keys": [], "voice_key": missing}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{r}");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn photos_small_bad_and_good(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;

    // Too small to show anything: ask for a better one.
    let tiny = app
        .upload(&c, "image", "image/png", common::png(120, 90))
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [],
               "new_turn": {"text": "ice on the pipe", "image_keys": [tiny], "voice_key": null}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "needs_clarification");
    assert_eq!(r["suggest_image"], true);
    assert!(r["question"].as_str().expect("q").contains("photo"));

    // Not an image at all.
    let junk = app
        .upload(&c, "image", "image/jpeg", b"definitely not a jpeg".to_vec())
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": "x", "image_keys": [junk], "voice_key": null}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{r}");

    // HEIC isn't accepted by the AI intake.
    let heic = app.upload(&c, "image", "image/heic", vec![1u8; 100]).await;
    let (status, _) = intake(
        &app,
        &c.token,
        json!({"history": [], "new_turn": {"text": "x", "image_keys": [heic], "voice_key": null}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A large photo of ice on the pipe: works (resized server-side) and gets media notes.
    let big = app
        .upload(&c, "image", "image/png", common::png(2400, 1600))
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [],
               "new_turn": {"text": "There is ice on the copper pipe", "image_keys": [big.clone()], "voice_key": null},
               "clarification_rounds_used": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "ready_for_confirmation");
    assert_eq!(r["problem"]["issue_type"], "ice_on_pipe");
    assert!(r["problem"]["media_notes"]
        .as_str()
        .expect("notes")
        .contains("technician must inspect"));
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn clarification_answered_with_a_new_photo(pool: PgPool) {
    let app = common::app(pool).await;
    let c = app.customer().await;
    let first = "My AC is running but not cooling";
    let (_, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac", "history": [], "new_turn": {"text": first, "image_keys": [], "voice_key": null}}),
    )
    .await;
    assert_eq!(r["status"], "needs_clarification");
    assert_eq!(r["suggest_image"], true);
    let q = r["question"].clone();
    let photo = app
        .upload(&c, "image", "image/jpeg", {
            let img = image::DynamicImage::ImageRgb8(image::ImageBuffer::from_pixel(
                800,
                600,
                image::Rgb([200, 200, 200]),
            ));
            let mut out = std::io::Cursor::new(Vec::new());
            img.write_to(&mut out, image::ImageFormat::Jpeg)
                .expect("jpeg");
            out.into_inner()
        })
        .await;
    let (status, r) = intake(
        &app,
        &c.token,
        json!({"category_hint": "ac",
               "history": [{"role": "customer", "text": first, "media": []}, {"role": "assistant", "text": q, "media": []}],
               "new_turn": {"text": null, "image_keys": [photo], "voice_key": null},
               "clarification_rounds_used": 1}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{r}");
    assert_eq!(r["status"], "ready_for_confirmation");
    assert!(r["problem"]["media_notes"]
        .as_str()
        .expect("notes")
        .starts_with("1 photo"));
    assert_eq!(r["problem"]["issue_type"], "not_cooling");
}
