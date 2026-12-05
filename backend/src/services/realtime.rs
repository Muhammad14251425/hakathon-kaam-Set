//! Realtime fan-out. Events are published to Redis channel `user:{id}`; every API instance
//! PSUBSCRIBEs to `user:*` and forwards messages to the WebSockets connected locally.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
    time::Duration,
};

use chrono::{DateTime, Utc};
use futures::StreamExt;
use redis::{aio::ConnectionManager, AsyncCommands};
use serde::Serialize;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::models::{FeedItem, Offer, RequestStatus, WorkerJob};

/// Server -> client events, serialised as `{type, data}`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data")]
pub enum Event {
    #[serde(rename = "request.new")]
    RequestNew(Box<FeedItem>),
    #[serde(rename = "request.cancelled")]
    RequestCancelled { request_id: Uuid },
    #[serde(rename = "offer.new")]
    OfferNew(Box<Offer>),
    #[serde(rename = "offer.updated")]
    OfferUpdated(Box<Offer>),
    #[serde(rename = "offer.withdrawn")]
    OfferWithdrawn { request_id: Uuid, offer_id: Uuid },
    #[serde(rename = "offer.accepted")]
    OfferAccepted(Box<WorkerJob>),
    #[serde(rename = "offer.closed")]
    OfferClosed { request_id: Uuid, offer_id: Uuid },
    #[serde(rename = "request.status")]
    RequestStatus {
        request_id: Uuid,
        status: RequestStatus,
    },
    #[serde(rename = "worker.location")]
    WorkerLocation {
        request_id: Uuid,
        lat: f64,
        lng: f64,
        updated_at: DateTime<Utc>,
    },
}

type Hub = Arc<RwLock<HashMap<Uuid, broadcast::Sender<Arc<str>>>>>;

#[derive(Clone)]
pub struct Realtime {
    redis: ConnectionManager,
    hub: Hub,
}

pub fn channel(user_id: Uuid) -> String {
    format!("user:{user_id}")
}

impl Realtime {
    pub fn new(redis: ConnectionManager) -> Self {
        Self {
            redis,
            hub: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Publish an event to one user (on every instance). Failures are logged, never returned:
    /// realtime is best effort and clients re-fetch on reconnect.
    pub async fn publish(&self, user_id: Uuid, event: Event) {
        let payload = match serde_json::to_string(&event) {
            Ok(p) => p,
            Err(e) => {
                tracing::error!(error = %e, "serialising event");
                return;
            }
        };
        let mut redis = self.redis.clone();
        let res: redis::RedisResult<i64> = redis.publish(channel(user_id), payload).await;
        if let Err(e) = res {
            tracing::warn!(error = %e, %user_id, "redis publish failed");
        }
    }

    /// Receiver for one connected socket of `user_id`.
    pub fn subscribe(&self, user_id: Uuid) -> broadcast::Receiver<Arc<str>> {
        let mut hub = match self.hub.write() {
            Ok(h) => h,
            Err(poisoned) => poisoned.into_inner(),
        };
        hub.entry(user_id)
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe()
    }

    /// Drop the local channel when the user's last socket on this instance has gone.
    pub fn release(&self, user_id: Uuid) {
        let mut hub = match self.hub.write() {
            Ok(h) => h,
            Err(poisoned) => poisoned.into_inner(),
        };
        if hub.get(&user_id).is_some_and(|tx| tx.receiver_count() == 0) {
            hub.remove(&user_id);
        }
    }

    fn deliver(&self, user_id: Uuid, payload: Arc<str>) {
        let hub = match self.hub.read() {
            Ok(h) => h,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(tx) = hub.get(&user_id) {
            let _ = tx.send(payload);
        }
    }

    /// Run forever: PSUBSCRIBE `user:*` and forward to local sockets, reconnecting with backoff.
    pub fn spawn_subscriber(&self, redis_url: String) {
        let this = self.clone();
        tokio::spawn(async move {
            let mut backoff = Duration::from_millis(500);
            loop {
                match this.subscribe_loop(&redis_url).await {
                    Ok(()) => tracing::warn!("redis pubsub stream ended; reconnecting"),
                    Err(e) => tracing::warn!(error = %e, "redis pubsub error; reconnecting"),
                }
                tokio::time::sleep(backoff).await;
                backoff = (backoff * 2).min(Duration::from_secs(10));
            }
        });
    }

    async fn subscribe_loop(&self, redis_url: &str) -> redis::RedisResult<()> {
        let client = redis::Client::open(redis_url)?;
        let mut pubsub = client.get_async_pubsub().await?;
        pubsub.psubscribe("user:*").await?;
        tracing::info!("realtime subscriber connected");
        let mut stream = pubsub.on_message();
        while let Some(msg) = stream.next().await {
            let channel = msg.get_channel_name().to_string();
            let Some(id) = channel
                .strip_prefix("user:")
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                continue;
            };
            let payload: String = match msg.get_payload() {
                Ok(p) => p,
                Err(_) => continue,
            };
            self.deliver(id, Arc::from(payload));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_shape() {
        let id = Uuid::nil();
        let v = serde_json::to_value(Event::RequestStatus {
            request_id: id,
            status: RequestStatus::InProgress,
        })
        .expect("json");
        assert_eq!(v["type"], "request.status");
        assert_eq!(v["data"]["status"], "in_progress");
        let v = serde_json::to_value(Event::OfferClosed {
            request_id: id,
            offer_id: id,
        })
        .expect("json");
        assert_eq!(v["type"], "offer.closed");
        assert!(v["data"]["offer_id"].is_string());
    }
}
