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
    db::seed::ensure_trades(&pool).await.expect("trades");
    let cfg = Config::for_tests(String::new());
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
