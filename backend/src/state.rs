use std::sync::Arc;

use redis::aio::ConnectionManager;
use sqlx::PgPool;

use crate::{
    ai::Ai,
    auth::sms::{LogSmsSender, SmsSender, WhatsAppSender},
    config::Config,
    jobs,
    services::{
        estimate::{EstimateProvider, MockEstimateProvider},
        push::Push,
        realtime::Realtime,
        storage::Storage,
    },
};

/// Shared application state. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub redis: ConnectionManager,
    pub cfg: Arc<Config>,
    pub sms: Arc<dyn SmsSender>,
    pub storage: Storage,
    pub estimator: Arc<dyn EstimateProvider>,
    pub realtime: Realtime,
    pub push: Push,
    pub ai: Ai,
}

impl AppState {
    pub async fn new(cfg: Config, db: PgPool) -> anyhow::Result<Self> {
        let client = redis::Client::open(cfg.redis_url.as_str())?;
        let redis = ConnectionManager::new(client).await?;
        let estimator: Arc<dyn EstimateProvider> = match cfg.estimate_provider.as_str() {
            "mock" => Arc::new(MockEstimateProvider),
            // "llm" => Arc::new(LlmEstimateProvider::new(..)), // MVP2
            other => anyhow::bail!("unknown ESTIMATE_PROVIDER `{other}` (only `mock` in MVP1)"),
        };
        let sms: Arc<dyn SmsSender> = match cfg.otp_sender.as_str() {
            "whatsapp" => match (
                &cfg.evolution_url,
                &cfg.evolution_api_key,
                &cfg.evolution_instance,
            ) {
                (Some(url), Some(key), Some(instance)) => {
                    Arc::new(WhatsAppSender::new(url, key, instance))
                }
                _ => anyhow::bail!("OTP_SENDER=whatsapp needs EVOLUTION_URL, EVOLUTION_API_KEY and EVOLUTION_INSTANCE"),
            },
            _ => Arc::new(LogSmsSender),
        };
        let ai = Ai::from_config(&cfg)?;
        Ok(Self {
            ai,
            storage: Storage::new(&cfg),
            push: Push::new(&cfg),
            realtime: Realtime::new(redis.clone()),
            sms,
            estimator,
            db,
            redis,
            cfg: Arc::new(cfg),
        })
    }

    /// Start background tasks: the Redis -> WebSocket subscriber, the bucket check and
    /// (if `RUN_JOBS`) the sweepers.
    pub async fn start_background(&self) {
        self.realtime.spawn_subscriber(self.cfg.redis_url.clone());
        let storage = self.storage.clone();
        tokio::spawn(async move { storage.ensure_bucket().await });
        if self.cfg.run_jobs {
            jobs::spawn_all(self.clone());
        }
    }
}
