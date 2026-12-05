use async_trait::async_trait;

/// Sends SMS messages. MVP1 only logs them; a real gateway (e.g. a local SMS aggregator) plugs in here.
#[async_trait]
pub trait SmsSender: Send + Sync {
    async fn send(&self, phone: &str, message: &str) -> anyhow::Result<()>;
}

pub struct LogSmsSender;

#[async_trait]
impl SmsSender for LogSmsSender {
    async fn send(&self, phone: &str, message: &str) -> anyhow::Result<()> {
        tracing::info!(%phone, %message, "SMS (log only)");
        Ok(())
    }
}
