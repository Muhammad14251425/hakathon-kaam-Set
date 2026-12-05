//! `/ai/intake` and `/ai/confirm` orchestration: validation, media, the provider call, the
//! deterministic rules and the fallbacks.

use redis::AsyncCommands;
use uuid::Uuid;

use super::{
    config::{AiConfig, UNSUPPORTED},
    llm::{IntakeContext, ModelIntake, ModelStatus, PreparedImage, MAX_CLARIFICATION_ROUNDS},
    rules,
    types::{Accepts, Confidence, IntakeBody, IntakeResponse, MediaType, Problem, TurnRole},
};
use crate::{
    error::{AppError, AppResult},
    services::storage::{key_belongs_to, UploadKind},
    state::AppState,
};

pub const MAX_HISTORY_TURNS: usize = 30;
pub const MAX_TEXT_CHARS: usize = 2000;
pub const MAX_NEW_IMAGES: usize = 4;
/// AI calls per user per hour.
pub const AI_CALLS_PER_HOUR: i64 = 60;

fn check_text(t: Option<&str>) -> AppResult<()> {
    if t.is_some_and(|t| t.chars().count() > MAX_TEXT_CHARS) {
        return Err(AppError::validation(format!(
            "text is longer than {MAX_TEXT_CHARS} characters"
        )));
    }
    Ok(())
}

fn check_hint(cfg: &AiConfig, hint: Option<&str>) -> AppResult<()> {
    match hint {
        Some(h) if cfg.category(h).is_none() => {
            Err(AppError::validation(format!("unknown category_hint `{h}`")))
        }
        _ => Ok(()),
    }
}

/// Validate the request body and key ownership.
fn validate(cfg: &AiConfig, user_id: Uuid, b: &IntakeBody) -> AppResult<()> {
    check_hint(cfg, b.category_hint.as_deref())?;
    if b.history.len() > MAX_HISTORY_TURNS {
        return Err(AppError::validation(format!(
            "history has more than {MAX_HISTORY_TURNS} turns"
        )));
    }
    for t in &b.history {
        check_text(t.text.as_deref())?;
        if t.role == TurnRole::Customer {
            for m in &t.media {
                let kind = match m.kind {
                    MediaType::Image => UploadKind::Image,
                    MediaType::Audio => UploadKind::Voice,
                };
                if !key_belongs_to(&m.key, user_id, &[kind]) {
                    return Err(AppError::validation("history media key is not yours"));
                }
            }
        }
    }
    check_text(b.new_turn.text.as_deref())?;
    if b.new_turn.image_keys.len() > MAX_NEW_IMAGES {
        return Err(AppError::validation(format!(
            "at most {MAX_NEW_IMAGES} images per turn"
        )));
    }
    if b.new_turn
        .image_keys
        .iter()
        .any(|k| !key_belongs_to(k, user_id, &[UploadKind::Image]))
    {
        return Err(AppError::validation("image key is not yours"));
    }
    if let Some(k) = &b.new_turn.voice_key {
        if !key_belongs_to(k, user_id, &[UploadKind::Voice]) {
            return Err(AppError::validation("voice key is not yours"));
        }
    }
    let empty_text = b
        .new_turn
        .text
        .as_deref()
        .is_none_or(|t| t.trim().is_empty());
    if empty_text && b.new_turn.image_keys.is_empty() && b.new_turn.voice_key.is_none() {
        return Err(AppError::validation("send text, a photo or a voice note"));
    }
    Ok(())
}

/// Per-user hourly limit on AI calls (they cost money).
pub async fn rate_limit(st: &AppState, user_id: Uuid) -> AppResult<()> {
    let key = format!("ai:rl:{user_id}");
    let mut redis = st.redis.clone();
    let n: i64 = redis.incr(&key, 1).await?;
    if n == 1 {
        let _: () = redis.expire(&key, 3600).await?;
    }
    if n > AI_CALLS_PER_HOUR {
        return Err(AppError::RateLimited(
            "Too many AI requests. Please try again later".into(),
        ));
    }
    Ok(())
}

fn clean_replies(v: Vec<String>) -> Vec<String> {
    v.into_iter()
        .map(|s| rules::truncate(&s, 60))
        .filter(|s| !s.is_empty())
        .take(4)
        .collect()
}

/// A ready response with the deterministic price tier.
pub fn ready(cfg: &AiConfig, problem: Problem, transcript: Option<String>) -> IntakeResponse {
    let price_tier = cfg.price_tier(problem.complexity_level);
    IntakeResponse::ReadyForConfirmation {
        transcript,
        problem,
        price_tier,
    }
}

/// Apply the rules to the model's reply: normalise the problem, cap clarification rounds,
/// and attach the price tier.
pub fn finish(
    cfg: &AiConfig,
    reply: ModelIntake,
    transcript: Option<String>,
    rounds_used: u32,
) -> IntakeResponse {
    let question = reply
        .question
        .map(|q| rules::truncate(&q, 300))
        .filter(|q| !q.is_empty());
    let mut problem = rules::normalize(reply.problem, cfg);
    let wants_question = reply.status == ModelStatus::NeedsClarification;
    match question {
        Some(q) if wants_question && rounds_used < MAX_CLARIFICATION_ROUNDS => {
            let accepts = if reply.accepts.is_empty() {
                vec![Accepts::Text, Accepts::Voice, Accepts::Image]
            } else {
                reply.accepts
            };
            IntakeResponse::NeedsClarification {
                transcript,
                question: q,
                quick_replies: clean_replies(reply.quick_replies),
                accepts,
                suggest_image: reply.suggest_image,
            }
        }
        q => {
            if wants_question {
                // Out of clarification rounds: go ahead with what we have.
                problem.confidence = Confidence::Low;
                if let Some(q) = q {
                    problem.open_questions.insert(0, q);
                }
                problem = rules::normalize(problem, cfg);
            }
            ready(cfg, problem, transcript)
        }
    }
}

/// `POST /ai/intake`
pub async fn intake(st: &AppState, user_id: Uuid, body: IntakeBody) -> AppResult<IntakeResponse> {
    let cfg = st.ai.cfg.clone();
    validate(&cfg, user_id, &body)?;
    if !body.new_turn.image_keys.is_empty() || body.new_turn.voice_key.is_some() {
        return Err(AppError::BadRequest(
            "photos and voice notes are not supported yet".into(),
        ));
    }
    rate_limit(st, user_id).await?;
    let rounds = body.clarification_rounds_used.min(10);
    let images: Vec<PreparedImage> = Vec::new();
    let ctx = IntakeContext {
        cfg: &cfg,
        category_hint: body.category_hint.as_deref(),
        history: &body.history,
        new_text: body
            .new_turn
            .text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty()),
        transcript: None,
        images: &images,
        new_images: 0,
        rounds_used: rounds,
    };
    match st.ai.provider.intake(&ctx).await {
        Ok(reply) => Ok(finish(&cfg, reply, None, rounds)),
        Err(e) => {
            tracing::warn!(error = %e, provider = st.ai.provider.name(), "AI intake failed; using fallback");
            let p = rules::fallback_problem(&cfg, ctx.category_hint, &ctx.customer_text());
            Ok(ready(&cfg, p, None))
        }
    }
}

/// True for a problem that can be turned into a request.
pub fn is_supported(p: &Problem) -> bool {
    p.category != UNSUPPORTED
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::types::SafetyFlag;

    fn reply(status: ModelStatus, question: Option<&str>) -> ModelIntake {
        ModelIntake {
            status,
            question: question.map(str::to_string),
            quick_replies: vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()],
            accepts: vec![],
            suggest_image: true,
            problem: rules::fallback_problem(
                &AiConfig::embedded().expect("cfg"),
                Some("ac"),
                "AC not cooling",
            ),
        }
    }

    fn medium(mut r: ModelIntake) -> ModelIntake {
        r.problem.confidence = Confidence::Medium;
        r.problem.complexity_level = 2;
        r.problem.open_questions.clear();
        r
    }

    #[test]
    fn question_is_returned_while_rounds_remain() {
        let cfg = AiConfig::embedded().expect("cfg");
        match finish(
            &cfg,
            reply(
                ModelStatus::NeedsClarification,
                Some("Is the fan spinning?"),
            ),
            None,
            2,
        ) {
            IntakeResponse::NeedsClarification {
                question,
                quick_replies,
                accepts,
                suggest_image,
                ..
            } => {
                assert_eq!(question, "Is the fan spinning?");
                assert_eq!(quick_replies.len(), 4, "at most 4 quick replies");
                assert_eq!(accepts.len(), 3, "defaults to text, voice, image");
                assert!(suggest_image);
            }
            other => panic!("expected a question, got {other:?}"),
        }
    }

    #[test]
    fn after_3_rounds_it_is_ready_with_low_confidence() {
        let cfg = AiConfig::embedded().expect("cfg");
        let r = medium(reply(
            ModelStatus::NeedsClarification,
            Some("Is the fan spinning?"),
        ));
        match finish(&cfg, r, Some("t".into()), 3) {
            IntakeResponse::ReadyForConfirmation {
                problem,
                price_tier,
                transcript,
            } => {
                assert_eq!(problem.confidence, Confidence::Low);
                assert_eq!(problem.complexity_level, 4);
                assert_eq!(price_tier.level, 4);
                assert_eq!(
                    problem.open_questions.first().map(String::as_str),
                    Some("Is the fan spinning?")
                );
                assert_eq!(transcript.as_deref(), Some("t"));
            }
            other => panic!("expected ready, got {other:?}"),
        }
    }

    #[test]
    fn ready_reply_keeps_level_and_adds_tier() {
        let cfg = AiConfig::embedded().expect("cfg");
        let r = medium(reply(ModelStatus::ReadyForConfirmation, None));
        match finish(&cfg, r, None, 0) {
            IntakeResponse::ReadyForConfirmation {
                problem,
                price_tier,
                ..
            } => {
                assert_eq!(problem.complexity_level, 2);
                assert_eq!(
                    (price_tier.price_min, price_tier.price_max),
                    (Some(1500), Some(2500))
                );
                assert_eq!(problem.safety_flag, SafetyFlag::None);
            }
            other => panic!("expected ready, got {other:?}"),
        }
        // A question without text is treated as ready.
        let r = medium(reply(ModelStatus::NeedsClarification, Some("  ")));
        assert!(matches!(
            finish(&cfg, r, None, 0),
            IntakeResponse::ReadyForConfirmation { .. }
        ));
    }
}
