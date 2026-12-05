//! AI problem intake (see `docs/AI_INTAKE.md`): the customer describes a problem by voice,
//! photos and/or text; the model asks follow-up questions when needed, then writes a problem
//! statement and a complexity level (1-4) that maps to a deterministic price tier.

use std::{path::Path, sync::Arc, time::Duration};

pub mod config;
pub mod intake;
pub mod llm;
pub mod media;
pub mod rules;
pub mod types;

use crate::config::Config;
use config::AiConfig;
use llm::{AiProvider, MockProvider, OpenAiProvider};

#[derive(Clone)]
pub struct Ai {
    pub cfg: Arc<AiConfig>,
    pub provider: Arc<dyn AiProvider>,
}

impl Ai {
    pub fn from_config(cfg: &Config) -> anyhow::Result<Self> {
        let ai_cfg = AiConfig::load(Path::new(&cfg.ai_config_dir))?;
        let provider: Arc<dyn AiProvider> = match cfg.ai_provider.as_str() {
            "openai" => {
                let key = cfg
                    .openai_api_key
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("AI_PROVIDER=openai needs OPENAI_API_KEY"))?;
                Arc::new(OpenAiProvider::new(
                    &cfg.openai_base_url,
                    key,
                    &cfg.openai_model,
                    &cfg.openai_transcribe_model,
                    Duration::from_secs(cfg.ai_timeout_secs),
                ))
            }
            _ => Arc::new(MockProvider),
        };
        tracing::info!(provider = provider.name(), model = %cfg.openai_model, "AI intake ready");
        Ok(Self {
            cfg: Arc::new(ai_cfg),
            provider,
        })
    }
}
