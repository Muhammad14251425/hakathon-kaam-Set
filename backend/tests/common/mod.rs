//! Shared helpers for integration tests. Each `#[sqlx::test]` gets a fresh database
//! (created on the compose Postgres from DATABASE_URL) with migrations applied.
#![allow(dead_code)]

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
    Router,
};
use http_body_util::BodyExt;
use kaarigar::{config::Config, db, AppState};
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
}

pub async fn app(pool: PgPool) -> TestApp {
    app_with(pool, Config::for_tests(String::new())).await
}

pub async fn app_with(pool: PgPool, cfg: Config) -> TestApp {
    db::seed::ensure_trades(&pool).await.expect("trades");
    let state = AppState::new(cfg, pool).await.expect("state");
    TestApp {
        router: kaarigar::router(state.clone()),
        state,
    }
}

impl TestApp {
    pub async fn call(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .expect("request");
        let res = self.router.clone().oneshot(req).await.expect("response");
        let status = res.status();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let json = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into()))
        };
        (status, json)
    }

    pub async fn get(&self, uri: &str, token: Option<&str>) -> (StatusCode, Value) {
        self.call(Method::GET, uri, token, None).await
    }

    pub async fn post(&self, uri: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, token, Some(body)).await
    }
}

/// A random, valid Pakistani mobile in E.164 so tests never share Redis rate-limit keys.
pub fn random_phone() -> String {
    let n = uuid::Uuid::new_v4().as_u128() % 1_000_000_000;
    format!("+923{n:09}")
}

pub struct Session {
    pub token: String,
    pub refresh: String,
    pub user_id: String,
    pub phone: String,
}

impl TestApp {
    /// Log in with the dev code 123456.
    pub async fn login(&self, phone: &str) -> Session {
        let (status, body) = self
            .post(
                "/api/v1/auth/otp/verify",
                None,
                serde_json::json!({"phone": phone, "code": "123456"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        Session {
            token: body["access_token"].as_str().expect("token").to_string(),
            refresh: body["refresh_token"].as_str().expect("refresh").to_string(),
            user_id: body["user"]["id"].as_str().expect("id").to_string(),
            phone: phone.to_string(),
        }
    }

    pub async fn customer(&self) -> Session {
        self.login(&random_phone()).await
    }

    /// Create an online worker with a profile at (lat, lng).
    pub async fn worker(&self, trade: &str, lat: f64, lng: f64, radius_km: i64) -> Session {
        let s = self.login(&random_phone()).await;
        let (status, body) = self
            .post(
                "/api/v1/worker/profile",
                Some(&s.token),
                serde_json::json!({
                    "trade_slug": trade, "name": "Test Worker", "base_lat": lat, "base_lng": lng,
                    "base_area_name": "Gulshan-e-Iqbal, Block 13", "work_radius_km": radius_km,
                    "experience_years": 5
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = self
            .call(
                Method::PATCH,
                "/api/v1/worker/status",
                Some(&s.token),
                Some(serde_json::json!({"is_online": true})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        s
    }
}

/// Move a point `km` kilometres north (1 degree latitude ~ 111.32 km).
pub fn north(lat: f64, km: f64) -> f64 {
    lat + km / 111.32
}

pub const LAT: f64 = 24.92;
pub const LNG: f64 = 67.09;
pub const ADDRESS: &str = "House 12, Street 4, Block 13-D, Gulshan-e-Iqbal, Karachi";

/// Body for `POST /requests` at (LAT, LNG).
pub fn request_body(trade: &str, radius: i64) -> Value {
    serde_json::json!({
        "trade_slug": trade,
        "description": "AC is not cooling since yesterday",
        "media_keys": [],
        "lat": LAT, "lng": LNG,
        "address_text": ADDRESS,
        "area_name": "Gulshan-e-Iqbal, Block 13",
        "search_radius_km": radius,
        "when_slot": "now",
        "ai_estimate": {
            "trade_slug": trade, "issue": "AC runs but is not cooling",
            "likely_cause": "Low gas or blocked coils", "usual_job": "Gas top-up and full service",
            "price_min_pkr": 2500, "price_max_pkr": 4500, "duration_text": "1 to 2 hrs", "confidence": 0.8
        }
    })
}

impl TestApp {
    /// Create a request and return its id.
    pub async fn create_request(
        &self,
        customer: &Session,
        trade: &str,
        radius: i64,
    ) -> (String, Value) {
        let (status, body) = self
            .post(
                "/api/v1/requests",
                Some(&customer.token),
                request_body(trade, radius),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        (body["id"].as_str().expect("id").to_string(), body)
    }

    pub async fn feed_ids(&self, worker: &Session) -> Vec<String> {
        let (status, body) = self.get("/api/v1/worker/feed", Some(&worker.token)).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["items"]
            .as_array()
            .expect("items")
            .iter()
            .filter_map(|i| i["id"].as_str().map(str::to_string))
            .collect()
    }
}

/// Every object key anywhere inside a JSON value.
pub fn all_keys(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                out.push(k.clone());
                all_keys(v, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|v| all_keys(v, out)),
        _ => {}
    }
}

impl TestApp {
    /// Serve the app on a random local port (with the Redis subscriber) for WebSocket tests.
    pub async fn serve(&self) -> std::net::SocketAddr {
        self.state
            .realtime
            .spawn_subscriber(self.state.cfg.redis_url.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().expect("addr");
        let router = self.router.clone();
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        // Give the PSUBSCRIBE a moment to be registered.
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        addr
    }

    pub async fn offer(
        &self,
        worker: &Session,
        request_id: &str,
        price: i64,
        eta: i64,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/api/v1/worker/requests/{request_id}/offers"),
            Some(&worker.token),
            serde_json::json!({"price_pkr": price, "eta_minutes": eta, "note": "Can come now"}),
        )
        .await
    }
}

impl TestApp {
    /// Presign and PUT a file into MinIO; returns the storage key.
    pub async fn upload(
        &self,
        s: &Session,
        kind: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> String {
        let (status, p) = self
            .post(
                "/api/v1/uploads/presign",
                Some(&s.token),
                serde_json::json!({"kind": kind, "content_type": content_type}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{p}");
        let url = p["upload_url"].as_str().expect("url");
        let res = reqwest::Client::new()
            .put(url)
            .header("content-type", content_type)
            .body(bytes)
            .send()
            .await
            .expect("put");
        assert!(res.status().is_success(), "upload failed: {}", res.status());
        p["key"].as_str().expect("key").to_string()
    }
}

/// A PNG of the given size.
pub fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::ImageBuffer::from_fn(w, h, |x, y| {
        image::Rgb([(x % 255) as u8, (y % 255) as u8, 90])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("png");
    out.into_inner()
}

/// Fake m4a whose mock transcription is `text`.
pub fn voice_saying(text: &str) -> Vec<u8> {
    let mut v = format!("TRANSCRIPT:{text}").into_bytes();
    v.push(0);
    v.resize(8192, 0);
    v
}
