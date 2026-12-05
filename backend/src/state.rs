use std::sync::Arc;

use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::config::Config;

/// Shared application state. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: ConnectionManager,
    pub cfg: Arc<Config>,
}

impl AppState {
    pub async fn new(cfg: Config, db: PgPool) -> anyhow::Result<Self> {
        let client = redis::Client::open(cfg.redis_url.as_str())?;
        let redis = ConnectionManager::new(client).await?;
        Ok(Self {
            db,
            redis,
            cfg: Arc::new(cfg),
        })
    }

    /// Start background tasks (realtime fan-out, sweepers). Filled in by later milestones.
    pub async fn start_background(&self) {}
}
