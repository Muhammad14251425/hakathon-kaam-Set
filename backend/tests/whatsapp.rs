mod common;

use std::sync::{Arc, Mutex};

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use kaarigar::{
    auth::sms::{SmsSender, WhatsAppSender},
    config::Config,
};
use serde_json::{json, Value};
use sqlx::PgPool;

/// (instance, apikey header, JSON body)
type Call = (String, Option<String>, Value);

#[derive(Clone, Default)]
struct Mock {
    calls: Arc<Mutex<Vec<Call>>>,
}

/// A fake Evolution API on 127.0.0.1:<random> that answers with `status`.
async fn mock_evolution(status: StatusCode) -> (String, Mock) {
    let mock = Mock::default();
    let app = Router::new()
        .route(
            "/message/sendText/{instance}",
            post(
                move |State(m): State<Mock>,
                      Path(instance): Path<String>,
                      headers: HeaderMap,
                      Json(body): Json<Value>| async move {
                    let key = headers
                        .get("apikey")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    if let Ok(mut c) = m.calls.lock() {
                        c.push((instance, key, body));
                    }
                    (status, Json(json!({"key": {"id": "x"}})))
                },
            ),
        )
        .with_state(mock.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/"), mock)
}

fn calls(m: &Mock) -> Vec<Call> {
    m.calls.lock().map(|c| c.clone()).unwrap_or_default()
}

#[tokio::test]
async fn sender_posts_digits_with_apikey() {
    let (url, mock) = mock_evolution(StatusCode::CREATED).await;
    let sender = WhatsAppSender::new(&url, "secret-key", "kaarigar");
    sender
        .send("+923001234567", "Your Kaarigar code is 123456.")
        .await
        .expect("send");
    let calls = calls(&mock);
    assert_eq!(calls.len(), 1);
    let (instance, key, body) = &calls[0];
    assert_eq!(instance, "kaarigar");
    assert_eq!(key.as_deref(), Some("secret-key"));
    assert_eq!(
        body,
        &json!({"number": "923001234567", "text": "Your Kaarigar code is 123456."})
    );
}

#[tokio::test]
async fn sender_errors_on_non_2xx_and_unreachable() {
    let (url, _) = mock_evolution(StatusCode::INTERNAL_SERVER_ERROR).await;
    let sender = WhatsAppSender::new(&url, "k", "i");
    assert!(sender.send("+923001234567", "hi").await.is_err());
    let sender = WhatsAppSender::new("http://127.0.0.1:1", "k", "i");
    assert!(sender.send("+923001234567", "hi").await.is_err());
}

fn whatsapp_cfg(url: &str) -> Config {
    let mut cfg = Config::for_tests(String::new());
    cfg.otp_sender = "whatsapp".into();
    cfg.evolution_url = Some(url.to_string());
    cfg.evolution_api_key = Some("secret-key".into());
    cfg.evolution_instance = Some("kaarigar".into());
    cfg
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn otp_request_sends_whatsapp_message(pool: PgPool) {
    let (url, mock) = mock_evolution(StatusCode::CREATED).await;
    let app = common::app_with(pool, whatsapp_cfg(&url)).await;
    let phone = common::random_phone();
    let (status, body) = app
        .post("/api/v1/auth/otp/request", None, json!({ "phone": phone }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let calls = calls(&mock);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].2["number"], phone.trim_start_matches('+'));
    let text = calls[0].2["text"].as_str().expect("text");
    assert!(text.starts_with("Your Kaarigar code is "), "{text}");
    assert!(
        text.ends_with(". It expires in 5 minutes. Don't share it with anyone."),
        "{text}"
    );
    let code: String = text.chars().filter(char::is_ascii_digit).take(6).collect();
    assert_eq!(code.len(), 6);

    // The code that was sent works.
    let (status, body) = app
        .post(
            "/api/v1/auth/otp/verify",
            None,
            json!({"phone": phone, "code": code}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrator = "kaarigar::MIGRATOR")]
async fn otp_request_returns_502_when_whatsapp_fails(pool: PgPool) {
    let (url, mock) = mock_evolution(StatusCode::INTERNAL_SERVER_ERROR).await;
    let app = common::app_with(pool.clone(), whatsapp_cfg(&url)).await;
    let phone = common::random_phone();
    for _ in 0..4 {
        let (status, body) = app
            .post("/api/v1/auth/otp/request", None, json!({ "phone": phone }))
            .await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
        assert_eq!(body["error"]["code"], "OTP_SEND_FAILED");
    }
    assert_eq!(
        calls(&mock).len(),
        4,
        "failed sends don't use up the rate limit"
    );
    let left: i64 = sqlx::query_scalar("select count(*) from otp_codes where phone = $1")
        .bind(&phone)
        .fetch_one(&pool)
        .await
        .expect("count");
    assert_eq!(left, 0, "no code left behind that the user never received");
}
