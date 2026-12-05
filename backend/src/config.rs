use std::env;

use anyhow::{Context, Result};

/// Runtime configuration, read once from environment variables.
#[derive(Clone, Debug)]
pub struct Config {
    pub bind_addr: String,
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub access_token_ttl_secs: i64,
    pub refresh_token_ttl_days: i64,
    pub dev_otp: bool,
    pub cors_permissive: bool,
    pub cors_origins: Vec<String>,
    pub run_jobs: bool,
    pub jobs_interval_secs: u64,
    pub s3_endpoint: String,
    pub s3_public_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_access_key: String,
    pub s3_secret_key: String,
    pub presign_ttl_secs: u64,
    pub estimate_provider: String,
    pub push_enabled: bool,
    pub expo_push_url: String,
    pub expo_access_token: Option<String>,
    /// `log` (default) or `whatsapp`.
    pub otp_sender: String,
    pub evolution_url: Option<String>,
    pub evolution_api_key: Option<String>,
    pub evolution_instance: Option<String>,
    /// `mock` (default) or `openai`.
    pub ai_provider: String,
    pub openai_api_key: Option<String>,
    pub openai_base_url: String,
    pub openai_model: String,
    pub openai_transcribe_model: String,
    pub ai_config_dir: String,
    pub ai_timeout_secs: u64,
}

/// Default vision chat model (checked against OpenAI's model list, Dec 2026).
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-6.2-sol";
/// Default transcription model; replaces whisper-1 / gpt-4o-*-transcribe (shut down 2027-02-26).
pub const DEFAULT_TRANSCRIBE_MODEL: &str = "gpt-transcribe";

fn opt(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn var(name: &str, default: &str) -> String {
    env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn flag(name: &str, default: bool) -> bool {
    match env::var(name) {
        Ok(v) => matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        Err(_) => default,
    }
}

fn num<T: std::str::FromStr>(name: &str, default: T) -> Result<T> {
    match env::var(name) {
        Ok(v) if !v.trim().is_empty() => v
            .trim()
            .parse::<T>()
            .ok()
            .with_context(|| format!("{name} must be a number")),
        _ => Ok(default),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let jwt_secret = var("JWT_SECRET", "");
        if jwt_secret.len() < 16 {
            anyhow::bail!("JWT_SECRET must be set (at least 16 characters)");
        }
        let s3_endpoint = var("S3_ENDPOINT", "http://localhost:9000");
        let otp_sender = var("OTP_SENDER", "log").to_ascii_lowercase();
        let (evolution_url, evolution_api_key, evolution_instance) = (
            opt("EVOLUTION_URL"),
            opt("EVOLUTION_API_KEY"),
            opt("EVOLUTION_INSTANCE"),
        );
        let ai_provider = var("AI_PROVIDER", "mock").to_ascii_lowercase();
        let openai_api_key = opt("OPENAI_API_KEY");
        match ai_provider.as_str() {
            "mock" => {}
            "openai" if openai_api_key.is_none() => {
                anyhow::bail!("AI_PROVIDER=openai needs OPENAI_API_KEY (or set AI_PROVIDER=mock)")
            }
            "openai" => {}
            other => anyhow::bail!("AI_PROVIDER must be `mock` or `openai`, got `{other}`"),
        }
        match otp_sender.as_str() {
            "log" => {}
            "whatsapp" => {
                for (name, v) in [
                    ("EVOLUTION_URL", &evolution_url),
                    ("EVOLUTION_API_KEY", &evolution_api_key),
                    ("EVOLUTION_INSTANCE", &evolution_instance),
                ] {
                    if v.is_none() {
                        anyhow::bail!("{name} must be set when OTP_SENDER=whatsapp");
                    }
                }
            }
            other => anyhow::bail!("OTP_SENDER must be `log` or `whatsapp`, got `{other}`"),
        }
        Ok(Self {
            bind_addr: var("BIND_ADDR", "0.0.0.0:8080"),
            database_url: env::var("DATABASE_URL").context("DATABASE_URL must be set")?,
            redis_url: var("REDIS_URL", "redis://localhost:6379"),
            jwt_secret,
            access_token_ttl_secs: num("ACCESS_TOKEN_TTL_SECS", 900)?,
            refresh_token_ttl_days: num("REFRESH_TOKEN_TTL_DAYS", 30)?,
            dev_otp: flag("DEV_OTP", false),
            cors_permissive: flag("CORS_PERMISSIVE", true),
            cors_origins: var("CORS_ORIGINS", "")
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            run_jobs: flag("RUN_JOBS", true),
            jobs_interval_secs: num("JOBS_INTERVAL_SECS", 15)?,
            s3_public_endpoint: var("S3_PUBLIC_ENDPOINT", &s3_endpoint),
            s3_endpoint,
            s3_region: var("S3_REGION", "us-east-1"),
            s3_bucket: var("S3_BUCKET", "kaarigar-media"),
            s3_access_key: var("S3_ACCESS_KEY", "kaarigar"),
            s3_secret_key: var("S3_SECRET_KEY", "kaarigar-secret"),
            presign_ttl_secs: num("PRESIGN_TTL_SECS", 900)?,
            estimate_provider: var("ESTIMATE_PROVIDER", "mock"),
            push_enabled: flag("PUSH_ENABLED", false),
            expo_push_url: var("EXPO_PUSH_URL", "https://exp.host/--/api/v2/push/send"),
            expo_access_token: env::var("EXPO_ACCESS_TOKEN")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            otp_sender,
            evolution_url,
            evolution_api_key,
            evolution_instance,
            ai_provider,
            openai_api_key,
            openai_base_url: var("OPENAI_BASE_URL", "https://api.openai.com/v1"),
            openai_model: var("OPENAI_MODEL", DEFAULT_OPENAI_MODEL),
            openai_transcribe_model: var("OPENAI_TRANSCRIBE_MODEL", DEFAULT_TRANSCRIBE_MODEL),
            ai_config_dir: var("AI_CONFIG_DIR", "config"),
            ai_timeout_secs: num("AI_TIMEOUT_SECS", 25)?,
        })
    }

    /// Config for tests: everything local, dev OTP on, push off.
    pub fn for_tests(database_url: String) -> Self {
        Self {
            bind_addr: "127.0.0.1:0".into(),
            database_url,
            redis_url: env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".into()),
            jwt_secret: "test-secret-test-secret-test-secret".into(),
            access_token_ttl_secs: 900,
            refresh_token_ttl_days: 30,
            dev_otp: true,
            cors_permissive: true,
            cors_origins: vec![],
            run_jobs: false,
            jobs_interval_secs: 15,
            s3_endpoint: "http://localhost:9000".into(),
            s3_public_endpoint: "http://localhost:9000".into(),
            s3_region: "us-east-1".into(),
            s3_bucket: "kaarigar-media".into(),
            s3_access_key: "kaarigar".into(),
            s3_secret_key: "kaarigar-secret".into(),
            presign_ttl_secs: 900,
            estimate_provider: "mock".into(),
            push_enabled: false,
            expo_push_url: "http://localhost:1/push".into(),
            expo_access_token: None,
            otp_sender: "log".into(),
            evolution_url: None,
            evolution_api_key: None,
            evolution_instance: None,
            ai_provider: "mock".into(),
            openai_api_key: None,
            openai_base_url: "http://127.0.0.1:1".into(),
            openai_model: DEFAULT_OPENAI_MODEL.into(),
            openai_transcribe_model: DEFAULT_TRANSCRIBE_MODEL.into(),
            ai_config_dir: "config".into(),
            ai_timeout_secs: 25,
        }
    }
}
