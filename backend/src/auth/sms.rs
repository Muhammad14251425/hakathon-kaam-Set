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

/// Sends OTP messages over WhatsApp through an Evolution API v2 instance:
/// `POST {url}/message/sendText/{instance}` with header `apikey` and `{"number", "text"}`.
pub struct WhatsAppSender {
    http: reqwest::Client,
    endpoint: String,
    api_key: String,
}

impl WhatsAppSender {
    pub fn new(url: &str, api_key: &str, instance: &str) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        Self {
            http,
            endpoint: format!(
                "{}/message/sendText/{}",
                url.trim_end_matches('/'),
                instance
            ),
            api_key: api_key.to_string(),
        }
    }
}

#[async_trait]
impl SmsSender for WhatsAppSender {
    async fn send(&self, phone: &str, message: &str) -> anyhow::Result<()> {
        // Evolution wants digits only: +923001234567 -> 923001234567.
        let number: String = phone.chars().filter(char::is_ascii_digit).collect();
        let res = self
            .http
            .post(&self.endpoint)
            .header("apikey", &self.api_key)
            .json(&serde_json::json!({ "number": number, "text": message }))
            .send()
            .await
            .map_err(|e| {
                tracing::warn!(%phone, error = %e.without_url(), "WhatsApp send failed");
                anyhow::anyhow!("WhatsApp request failed")
            })?;
        let status = res.status();
        if !status.is_success() {
            tracing::warn!(%phone, %status, "WhatsApp send rejected");
            anyhow::bail!("WhatsApp send returned {status}");
        }
        tracing::info!(%phone, %status, "OTP sent over WhatsApp");
        Ok(())
    }
}
