//! Expo push notifications. Sending is fire-and-forget on a spawned task; failures are logged.

use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::config::Config;

#[derive(Clone)]
pub struct Push {
    http: reqwest::Client,
    enabled: bool,
    url: String,
    access_token: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ExpoMessage {
    to: String,
    title: String,
    body: String,
    data: Value,
    sound: &'static str,
    priority: &'static str,
    #[serde(rename = "channelId")]
    channel_id: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub enum Audience {
    Customer,
    Worker,
}

impl Push {
    pub fn new(cfg: &Config) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Self {
            http,
            enabled: cfg.push_enabled,
            url: cfg.expo_push_url.clone(),
            access_token: cfg.expo_access_token.clone(),
        }
    }

    /// Look up the user's Expo token for the given app role and send (in the background).
    pub async fn notify(
        &self,
        db: &PgPool,
        user_id: Uuid,
        audience: Audience,
        title: &str,
        body: &str,
        data: Value,
    ) {
        let token = match audience {
            Audience::Customer => {
                sqlx::query_scalar!(
                    "select expo_push_token from customer_profiles where user_id = $1",
                    user_id
                )
                .fetch_optional(db)
                .await
            }
            Audience::Worker => {
                sqlx::query_scalar!(
                    "select expo_push_token from worker_profiles where user_id = $1",
                    user_id
                )
                .fetch_optional(db)
                .await
            }
        };
        let token = match token {
            Ok(Some(Some(t))) if !t.is_empty() => t,
            Ok(_) => return,
            Err(e) => {
                tracing::warn!(error = %e, "push token lookup failed");
                return;
            }
        };
        self.send(vec![ExpoMessage {
            to: token,
            title: title.into(),
            body: body.into(),
            data,
            sound: "default",
            priority: "high",
            channel_id: "default",
        }]);
    }

    fn send(&self, messages: Vec<ExpoMessage>) {
        if !self.enabled {
            for m in &messages {
                tracing::debug!(to = %m.to, title = %m.title, body = %m.body, "push (disabled)");
            }
            return;
        }
        let this = self.clone();
        tokio::spawn(async move {
            let mut req = this.http.post(&this.url).json(&messages);
            if let Some(t) = &this.access_token {
                req = req.bearer_auth(t);
            }
            match req.send().await {
                Ok(res) if res.status().is_success() => {
                    tracing::debug!(count = messages.len(), "push sent")
                }
                Ok(res) => tracing::warn!(status = %res.status(), "expo push rejected"),
                Err(e) => tracing::warn!(error = %e, "expo push failed"),
            }
        });
    }
}
