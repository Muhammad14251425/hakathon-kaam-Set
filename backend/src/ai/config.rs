//! Category and pricing configuration. Loaded at startup from `AI_CONFIG_DIR`
//! (`categories/<slug>.json` + `pricing_config.json`); the copies in `backend/config/` are
//! embedded as a fallback so the Docker image needs no extra files.

use std::{collections::BTreeMap, path::Path};

use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};

use super::types::{Likelihood, PriceMode, PriceTier};

const EMBEDDED_PRICING: &str = include_str!("../../config/pricing_config.json");
const EMBEDDED_CATEGORIES: [&str; 6] = [
    include_str!("../../config/categories/ac.json"),
    include_str!("../../config/categories/plumber.json"),
    include_str!("../../config/categories/electrician.json"),
    include_str!("../../config/categories/mechanic.json"),
    include_str!("../../config/categories/carpenter.json"),
    include_str!("../../config/categories/painter.json"),
];

pub const UNSUPPORTED: &str = "unsupported";
pub const UNKNOWN_ISSUE: &str = "unknown";

/// Text in up to three languages; `en` is required.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Localized<T> {
    pub en: T,
    pub roman_ur: Option<T>,
    pub ur: Option<T>,
}

/// Customer language, detected from what they wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    RomanUr,
    Ur,
}

impl<T: Clone> Localized<T> {
    pub fn get(&self, lang: Lang) -> T {
        match lang {
            Lang::RomanUr => self.roman_ur.clone().unwrap_or_else(|| self.en.clone()),
            Lang::Ur => self
                .ur
                .clone()
                .or_else(|| self.roman_ur.clone())
                .unwrap_or_else(|| self.en.clone()),
            Lang::En => self.en.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CauseConfig {
    pub cause: String,
    pub likelihood: Likelihood,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueType {
    pub key: String,
    pub label: String,
    pub typical_level: u8,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub possible_causes: Vec<CauseConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarifyingQuestion {
    pub id: String,
    pub purpose: String,
    pub question: Localized<String>,
    pub quick_replies: Localized<Vec<String>>,
    #[serde(default)]
    pub suggest_image: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryConfig {
    pub slug: String,
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub issue_types: Vec<IssueType>,
    #[serde(default)]
    pub symptoms: Vec<String>,
    #[serde(default)]
    pub clarifying_questions: Vec<ClarifyingQuestion>,
    #[serde(default)]
    pub safety_triggers: Vec<String>,
    /// "1".."4" -> example issues
    #[serde(default)]
    pub level_examples: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelConfig {
    pub label: String,
    pub mode: PriceMode,
    pub price_min: Option<i32>,
    pub price_max: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingConfig {
    pub currency: String,
    pub disclaimer: String,
    pub levels: BTreeMap<String, LevelConfig>,
}

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub categories: Vec<CategoryConfig>,
    pub pricing: PricingConfig,
}

impl AiConfig {
    /// Embedded configuration (always valid; checked by a unit test).
    pub fn embedded() -> anyhow::Result<Self> {
        let pricing =
            serde_json::from_str(EMBEDDED_PRICING).context("embedded pricing_config.json")?;
        let categories = EMBEDDED_CATEGORIES
            .iter()
            .map(|s| serde_json::from_str(s).context("embedded category config"))
            .collect::<anyhow::Result<Vec<CategoryConfig>>>()?;
        let cfg = Self {
            categories,
            pricing,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Load from `dir` if it has the files, otherwise use the embedded copies.
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        let pricing_path = dir.join("pricing_config.json");
        let cat_dir = dir.join("categories");
        if !pricing_path.is_file() || !cat_dir.is_dir() {
            tracing::info!(dir = %dir.display(), "AI config dir not found; using embedded config");
            return Self::embedded();
        }
        let pricing: PricingConfig = serde_json::from_str(
            &std::fs::read_to_string(&pricing_path).context("reading pricing_config.json")?,
        )
        .context("parsing pricing_config.json")?;
        let mut categories = Vec::new();
        let mut paths: Vec<_> = std::fs::read_dir(&cat_dir)?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        paths.sort();
        for p in paths {
            let c: CategoryConfig = serde_json::from_str(&std::fs::read_to_string(&p)?)
                .with_context(|| format!("parsing {}", p.display()))?;
            categories.push(c);
        }
        let cfg = Self {
            categories,
            pricing,
        };
        cfg.validate()?;
        tracing::info!(dir = %dir.display(), categories = cfg.categories.len(), "loaded AI config");
        Ok(cfg)
    }

    fn validate(&self) -> anyhow::Result<()> {
        if self.categories.is_empty() {
            bail!("no AI categories configured");
        }
        for c in &self.categories {
            if c.slug.is_empty()
                || c.slug == UNSUPPORTED
                || !c
                    .slug
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '_')
            {
                bail!("invalid category slug `{}`", c.slug);
            }
            if c.issue_types
                .iter()
                .any(|i| !(1..=4).contains(&i.typical_level))
            {
                bail!("category `{}`: typical_level must be 1..4", c.slug);
            }
        }
        for level in 1..=4u8 {
            let l = self
                .pricing
                .levels
                .get(&level.to_string())
                .with_context(|| format!("pricing level {level} missing"))?;
            if l.mode == PriceMode::FixedRange && (l.price_min.is_none() || l.price_max.is_none()) {
                bail!("pricing level {level}: fixed_range needs price_min and price_max");
            }
        }
        Ok(())
    }

    pub fn category(&self, slug: &str) -> Option<&CategoryConfig> {
        self.categories.iter().find(|c| c.slug == slug)
    }

    pub fn slugs(&self) -> Vec<String> {
        self.categories.iter().map(|c| c.slug.clone()).collect()
    }

    /// Deterministic price tier for a complexity level (levels outside 1..4 are clamped).
    pub fn price_tier(&self, level: u8) -> PriceTier {
        let level = level.clamp(1, 4);
        let l = self.pricing.levels.get(&level.to_string());
        let (label, mode, min, max) = match l {
            Some(l) => (l.label.clone(), l.mode, l.price_min, l.price_max),
            None => (
                "Request a quote".to_string(),
                PriceMode::RequestQuote,
                None,
                None,
            ),
        };
        let (price_min, price_max) = match mode {
            PriceMode::FixedRange => (min, max),
            PriceMode::RequestQuote => (None, None),
        };
        PriceTier {
            level,
            label,
            price_min,
            price_max,
            currency: self.pricing.currency.clone(),
            mode,
            disclaimer: self.pricing.disclaimer.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_config_is_valid_and_has_all_trades() {
        let cfg = AiConfig::embedded().expect("embedded");
        for (slug, _) in crate::db::seed::TRADES {
            assert!(cfg.category(slug).is_some(), "{slug}");
        }
        assert!(cfg.category("ac").expect("ac").issue_types.len() >= 5);
    }

    #[test]
    fn price_tiers_match_spec() {
        let cfg = AiConfig::embedded().expect("embedded");
        let t = cfg.price_tier(1);
        assert_eq!(
            (t.label.as_str(), t.price_min, t.price_max),
            ("Simple fix", Some(1000), Some(1000))
        );
        let t = cfg.price_tier(2);
        assert_eq!(
            (t.price_min, t.price_max, t.mode),
            (Some(1500), Some(2500), PriceMode::FixedRange)
        );
        assert_eq!(t.midpoint(), Some(2000));
        let t = cfg.price_tier(3);
        assert_eq!(
            (t.label.as_str(), t.price_min, t.price_max),
            ("Major repair", Some(5000), Some(10000))
        );
        let t = cfg.price_tier(4);
        assert_eq!(
            (t.mode, t.price_min, t.price_max),
            (PriceMode::RequestQuote, None, None)
        );
        assert_eq!(t.midpoint(), None);
        assert_eq!(t.currency, "PKR");
        assert!(t.disclaimer.starts_with("Indicative estimate only."));
        assert_eq!(cfg.price_tier(0).level, 1);
        assert_eq!(cfg.price_tier(9).level, 4);
    }

    #[test]
    fn load_from_dir_and_fallback() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config");
        let cfg = AiConfig::load(&dir).expect("load");
        assert_eq!(cfg.categories.len(), 6);
        let cfg = AiConfig::load(Path::new("/definitely/not/here")).expect("fallback");
        assert_eq!(cfg.categories.len(), 6);
    }

    #[test]
    fn localized_fallbacks() {
        let l = Localized {
            en: "a".to_string(),
            roman_ur: Some("b".to_string()),
            ur: None,
        };
        assert_eq!(l.get(Lang::En), "a");
        assert_eq!(l.get(Lang::RomanUr), "b");
        assert_eq!(l.get(Lang::Ur), "b");
    }
}
