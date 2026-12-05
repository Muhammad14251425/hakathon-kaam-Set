//! AI intake API types. These mirror the contract in `docs/AI_INTAKE.md` exactly.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaType {
    Image,
    Audio,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MediaRef {
    #[serde(rename = "type")]
    pub kind: MediaType,
    pub key: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TurnRole {
    Customer,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Turn {
    pub role: TurnRole,
    pub text: Option<String>,
    #[serde(default)]
    pub media: Vec<MediaRef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
pub struct NewTurn {
    pub text: Option<String>,
    #[serde(default)]
    pub image_keys: Vec<String>,
    pub voice_key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Likelihood {
    MoreLikely,
    Possible,
    LessLikely,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SafetyFlag {
    None,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PossibleCause {
    pub cause: String,
    pub likelihood: Likelihood,
}

/// The AI's structured problem statement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Problem {
    pub title: String,
    /// 2–4 sentences, plain English, for workers.
    pub problem_statement: String,
    /// In the customer's language.
    pub customer_facing_summary: String,
    /// A trade slug (`ac`, `plumber`, ...) or `unsupported`.
    pub category: String,
    /// Key from the category config, or `unknown`.
    pub issue_type: String,
    pub observations: Vec<String>,
    pub possible_causes: Vec<PossibleCause>,
    /// 1..4
    pub complexity_level: u8,
    pub complexity_reason: String,
    pub confidence: Confidence,
    pub safety_flag: SafetyFlag,
    pub safety_note: Option<String>,
    pub open_questions: Vec<String>,
    pub media_notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PriceMode {
    FixedRange,
    RequestQuote,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PriceTier {
    pub level: u8,
    pub label: String,
    /// null when mode = request_quote
    pub price_min: Option<i32>,
    pub price_max: Option<i32>,
    /// Always "PKR".
    pub currency: String,
    pub mode: PriceMode,
    pub disclaimer: String,
}

impl PriceTier {
    /// Midpoint of a fixed range (used as the "median price" for offer scoring).
    pub fn midpoint(&self) -> Option<i32> {
        match (self.mode, self.price_min, self.price_max) {
            (PriceMode::FixedRange, Some(a), Some(b)) => Some((a + b) / 2),
            _ => None,
        }
    }
}

/// Confirmed AI intake stored on a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct AiIntake {
    pub problem: Problem,
    pub price_tier: PriceTier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Accepts {
    Text,
    Voice,
    Image,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct IntakeBody {
    pub category_hint: Option<String>,
    #[serde(default)]
    pub history: Vec<Turn>,
    pub new_turn: NewTurn,
    #[serde(default)]
    pub clarification_rounds_used: u32,
}

/// Response of `POST /ai/intake`, tagged by `status`.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum IntakeResponse {
    NeedsClarification {
        transcript: Option<String>,
        question: String,
        quick_replies: Vec<String>,
        accepts: Vec<Accepts>,
        suggest_image: bool,
    },
    ReadyForConfirmation {
        transcript: Option<String>,
        problem: Problem,
        price_tier: PriceTier,
    },
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct PriceTierBody {
    pub complexity_level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CustomerAction {
    Agree,
    Edit,
    DisagreeLevel,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ConfirmBody {
    pub problem: Problem,
    pub customer_action: CustomerAction,
    pub edited_text: Option<String>,
    pub customer_note: Option<String>,
}

/// Response of `POST /ai/confirm`, tagged by `status`.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ConfirmResponse {
    Confirmed {
        final_problem: Problem,
        price_tier: PriceTier,
    },
    ReadyForConfirmation {
        problem: Problem,
        price_tier: PriceTier,
        explanation: Option<String>,
    },
}
