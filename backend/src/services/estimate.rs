//! AI estimate. MVP1 ships a mock; a real provider (speech-to-text + LLM) plugs into the trait.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Default)]
pub struct EstimateInput {
    pub trade_hint: Option<String>,
    pub text: Option<String>,
    pub voice_url: Option<String>,
    pub media_urls: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Estimate {
    pub trade_slug: String,
    pub issue: String,
    pub likely_cause: String,
    pub usual_job: String,
    pub price_min_pkr: i32,
    pub price_max_pkr: i32,
    pub duration_text: String,
    /// 0..1
    pub confidence: f64,
}

impl Estimate {
    /// Middle of the price range, used by offer scoring and to prefill the offer sheet.
    pub fn median_price(&self) -> i32 {
        (self.price_min_pkr + self.price_max_pkr) / 2
    }
}

#[derive(Debug, thiserror::Error)]
pub enum EstimateError {
    #[error("estimate provider failed: {0}")]
    Provider(String),
}

#[async_trait]
pub trait EstimateProvider: Send + Sync {
    async fn estimate(&self, input: EstimateInput) -> Result<Estimate, EstimateError>;
}

/// Fixed realistic answers per trade (values from the prototype).
pub struct MockEstimateProvider;

/// The mock's answer for a trade; unknown slugs fall back to `ac`.
pub fn mock_for_trade(slug: &str) -> Estimate {
    let (trade, issue, cause, job, min, max, duration) = match slug {
        "plumber" => (
            "plumber",
            "Kitchen tap leaking under the sink",
            "Worn washer or loose pipe joint",
            "Replace washer and reseal the joint",
            800,
            2000,
            "30 to 60 min",
        ),
        "electrician" => (
            "electrician",
            "Fan stopped, switch sparks",
            "Burnt switch or loose wiring",
            "Replace switch and check fan capacitor",
            700,
            1800,
            "30 to 60 min",
        ),
        "mechanic" => (
            "mechanic",
            "Car will not start, clicking sound",
            "Weak battery or faulty starter",
            "Battery test, jump start or starter repair",
            1500,
            6000,
            "1 to 3 hrs",
        ),
        "carpenter" => (
            "carpenter",
            "Wardrobe door off its hinge",
            "Broken hinge or stripped screw holes",
            "Replace hinges and refix the door",
            1000,
            2500,
            "1 to 2 hrs",
        ),
        "painter" => (
            "painter",
            "Damp patches on one bedroom wall",
            "Seepage from outside wall or roof",
            "Damp-proof treatment and repaint the wall",
            6000,
            12000,
            "1 to 2 days",
        ),
        _ => (
            "ac",
            "AC runs but is not cooling",
            "Low gas or blocked coils",
            "Gas top-up and full service",
            2500,
            4500,
            "1 to 2 hrs",
        ),
    };
    Estimate {
        trade_slug: trade.into(),
        issue: issue.into(),
        likely_cause: cause.into(),
        usual_job: job.into(),
        price_min_pkr: min,
        price_max_pkr: max,
        duration_text: duration.into(),
        confidence: 0.82,
    }
}

/// Very small keyword guess for typed descriptions (English + common Roman Urdu words).
fn guess_trade(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    let rules: [(&str, &[&str]); 6] = [
        (
            "plumber",
            &[
                "tap", "leak", "pipe", "nal", "pani", "water", "drain", "toilet", "flush",
            ],
        ),
        (
            "electrician",
            &[
                "fan", "switch", "wiring", "spark", "light", "bijli", "socket", "ups",
            ],
        ),
        (
            "mechanic",
            &[
                "car", "bike", "engine", "start", "gari", "battery", "brake", "tyre",
            ],
        ),
        (
            "carpenter",
            &[
                "door", "wardrobe", "hinge", "wood", "darwaza", "cupboard", "table",
            ],
        ),
        (
            "painter",
            &["paint", "damp", "wall", "rang", "seepage", "deewar"],
        ),
        ("ac", &["ac", "cooling", "air condition", "split", "thanda"]),
    ];
    let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).collect();
    rules.iter().find_map(|(slug, kws)| {
        kws.iter()
            .any(|k| {
                if k.contains(' ') {
                    t.contains(k)
                } else {
                    words.contains(k)
                }
            })
            .then_some(*slug)
    })
}

#[async_trait]
impl EstimateProvider for MockEstimateProvider {
    async fn estimate(&self, input: EstimateInput) -> Result<Estimate, EstimateError> {
        let slug = input
            .trade_hint
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| input.text.as_deref().and_then(guess_trade))
            .unwrap_or("ac");
        Ok(mock_for_trade(slug))
    }
}

// TODO(MVP2): LlmEstimateProvider
// pub struct LlmEstimateProvider { stt: Box<dyn SpeechToText>, llm: Box<dyn Llm> }
// #[async_trait]
// impl EstimateProvider for LlmEstimateProvider {
//     async fn estimate(&self, input: EstimateInput) -> Result<Estimate, EstimateError> {
//         // 1. download voice_url, transcribe (Urdu/English) with a speech-to-text API
//         // 2. prompt an LLM with transcript + text + trade list, ask for the Estimate JSON
//         // 3. validate ranges, clamp confidence, fall back to mock_for_trade on failure
//         todo!()
//     }
// }

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn defaults_to_ac() {
        let e = MockEstimateProvider
            .estimate(EstimateInput::default())
            .await
            .expect("estimate");
        assert_eq!(e.trade_slug, "ac");
        assert_eq!((e.price_min_pkr, e.price_max_pkr), (2500, 4500));
        assert_eq!(e.median_price(), 3500);
    }

    #[tokio::test]
    async fn uses_hint_then_text() {
        let p = MockEstimateProvider;
        let e = p
            .estimate(EstimateInput {
                trade_hint: Some("painter".into()),
                ..Default::default()
            })
            .await
            .expect("estimate");
        assert_eq!((e.trade_slug.as_str(), e.price_min_pkr), ("painter", 6000));
        let e = p
            .estimate(EstimateInput {
                text: Some("Kitchen tap is leaking".into()),
                ..Default::default()
            })
            .await
            .expect("estimate");
        assert_eq!(e.trade_slug, "plumber");
    }

    #[test]
    fn every_trade_has_values() {
        for (slug, _) in crate::db::seed::TRADES {
            let e = mock_for_trade(slug);
            assert_eq!(e.trade_slug, slug);
            assert!(e.price_min_pkr < e.price_max_pkr);
        }
    }
}
