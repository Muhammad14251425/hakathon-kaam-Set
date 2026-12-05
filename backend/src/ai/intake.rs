//! `/ai/intake` and `/ai/confirm` orchestration: validation, media, the provider call, the
//! deterministic rules and the fallbacks.

use redis::AsyncCommands;
use uuid::Uuid;

use super::{
    config::{AiConfig, Lang, UNSUPPORTED},
    llm::{
        AudioClip, IntakeContext, ModelIntake, ModelStatus, PreparedImage, ReassessContext,
        MAX_CLARIFICATION_ROUNDS,
    },
    media, rules,
    types::{
        Accepts, AiIntake, Confidence, ConfirmBody, ConfirmResponse, CustomerAction, IntakeBody,
        IntakeResponse, MediaType, Problem, SafetyFlag, TurnRole,
    },
};
use crate::{
    error::{AppError, AppResult},
    services::storage::{key_belongs_to, UploadKind},
    state::AppState,
};

pub const MAX_HISTORY_TURNS: usize = 30;
pub const MAX_TEXT_CHARS: usize = 2000;
pub const MAX_NEW_IMAGES: usize = 4;
/// Most images sent to the model per call (newest kept).
pub const MAX_MODEL_IMAGES: usize = 6;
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

fn say(lang: Lang, en: &str, roman_ur: &str, ur: &str) -> String {
    match lang {
        Lang::En => en,
        Lang::RomanUr => roman_ur,
        Lang::Ur => ur,
    }
    .to_string()
}

fn ask(
    question: String,
    transcript: Option<String>,
    accepts: Vec<Accepts>,
    suggest_image: bool,
) -> IntakeResponse {
    IntakeResponse::NeedsClarification {
        transcript,
        question,
        quick_replies: vec![],
        accepts,
        suggest_image,
    }
}

/// Language of what the customer has written so far (English when there is no text).
fn body_lang(body: &IntakeBody) -> Lang {
    let mut text: String = body
        .history
        .iter()
        .filter(|t| t.role == TurnRole::Customer)
        .filter_map(|t| t.text.clone())
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(t) = &body.new_turn.text {
        text.push(' ');
        text.push_str(t);
    }
    rules::detect_lang(&text)
}

/// Load images for the model: earlier customer photos (best effort) plus the new ones.
/// Returns (earlier, new).
async fn load_images(
    st: &AppState,
    body: &IntakeBody,
) -> AppResult<(Vec<PreparedImage>, Vec<PreparedImage>)> {
    for k in &body.new_turn.image_keys {
        media::check_image_key(k)?;
    }
    let mut new = Vec::new();
    for k in &body.new_turn.image_keys {
        let bytes = st.storage.get_bytes(k, media::MAX_MEDIA_BYTES).await?;
        new.push(media::prepare_image(&bytes)?);
    }
    let history_keys: Vec<&str> = body
        .history
        .iter()
        .filter(|t| t.role == TurnRole::Customer)
        .flat_map(|t| t.media.iter())
        .filter(|m| m.kind == MediaType::Image)
        .map(|m| m.key.as_str())
        .collect();
    let room = MAX_MODEL_IMAGES.saturating_sub(new.len());
    let skip = history_keys.len().saturating_sub(room);
    let mut old = Vec::new();
    for k in history_keys.into_iter().skip(skip) {
        if media::check_image_key(k).is_err() {
            continue;
        }
        if let Ok(bytes) = st.storage.get_bytes(k, media::MAX_MEDIA_BYTES).await {
            if let Ok(img) = media::prepare_image(&bytes) {
                old.push(img);
            }
        }
    }
    Ok((old, new))
}

/// What the voice note said: `Ok(transcript)`, or a response asking to re-record / type.
async fn transcribe(
    st: &AppState,
    key: &str,
    lang: Lang,
) -> AppResult<Result<String, IntakeResponse>> {
    let (filename, mime) = media::audio_meta(key)?;
    let bytes = st.storage.get_bytes(key, media::MAX_MEDIA_BYTES).await?;
    media::check_audio(&bytes, key)?;
    let clip = AudioClip {
        bytes,
        filename,
        mime: mime.to_string(),
    };
    let accepts = vec![Accepts::Voice, Accepts::Text];
    match st.ai.provider.transcribe(&clip).await {
        Ok(t) => {
            let t = t.trim().to_string();
            if t.chars().filter(|c| c.is_alphabetic()).count() < 3 {
                return Ok(Err(ask(
                    say(
                        lang,
                        "We couldn't hear that clearly. Please record again in a quiet place, or type the problem.",
                        "Hum theek se sun nahi sake. Baraye meherbani khamosh jagah par dobara record karein, ya masla likh dein.",
                        "ہم ٹھیک سے سن نہیں سکے۔ براہ مہربانی خاموش جگہ پر دوبارہ ریکارڈ کریں، یا مسئلہ لکھ دیں۔",
                    ),
                    Some(t),
                    accepts,
                    false,
                )));
            }
            Ok(Ok(t))
        }
        Err(e) => {
            tracing::warn!(error = %e, provider = st.ai.provider.name(), "transcription failed");
            Ok(Err(ask(
                say(
                    lang,
                    "We couldn't process your voice note. Please record it again or type the problem.",
                    "Aap ka voice note process nahi ho saka. Dobara record karein ya masla likh dein.",
                    "آپ کا وائس نوٹ پراسیس نہیں ہو سکا۔ دوبارہ ریکارڈ کریں یا مسئلہ لکھ دیں۔",
                ),
                None,
                accepts,
                false,
            )))
        }
    }
}

/// `POST /ai/intake`
pub async fn intake(st: &AppState, user_id: Uuid, body: IntakeBody) -> AppResult<IntakeResponse> {
    let cfg = st.ai.cfg.clone();
    validate(&cfg, user_id, &body)?;
    if let Some(k) = &body.new_turn.voice_key {
        media::audio_meta(k)?;
    }
    for k in &body.new_turn.image_keys {
        media::check_image_key(k)?;
    }
    rate_limit(st, user_id).await?;
    let rounds = body.clarification_rounds_used.min(10);
    let lang = body_lang(&body);

    // (a) Voice first: never guess when it can't be understood.
    let transcript = match &body.new_turn.voice_key {
        Some(k) => match transcribe(st, k, lang).await? {
            Ok(t) => Some(t),
            Err(response) => return Ok(response),
        },
        None => None,
    };
    let lang = match &transcript {
        Some(t) => rules::detect_lang(&format!(
            "{} {t}",
            body.new_turn.text.as_deref().unwrap_or("")
        )),
        None => lang,
    };

    // Photos too small to show anything: ask for a better one.
    let (old_images, new_images) = load_images(st, &body).await?;
    if new_images
        .iter()
        .any(|i| i.width.min(i.height) < media::MIN_IMAGE_SIDE)
    {
        return Ok(ask(
            say(
                lang,
                "This photo is too small to see the problem. Please take a closer, well-lit photo.",
                "Yeh photo bohat chhoti hai, masla nazar nahi aa raha. Qareeb se, roshni mein photo lein.",
                "یہ تصویر بہت چھوٹی ہے، مسئلہ نظر نہیں آ رہا۔ قریب سے، روشنی میں تصویر لیں۔",
            ),
            transcript,
            vec![Accepts::Image, Accepts::Text],
            true,
        ));
    }
    let new_count = new_images.len();
    let mut images = old_images;
    images.extend(new_images);

    // (b, c) Analyse text, transcript and photos together.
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
        transcript: transcript.as_deref(),
        images: &images,
        new_images: new_count,
        rounds_used: rounds,
    };
    tracing::info!(
        provider = st.ai.provider.name(),
        rounds,
        images = images.len(),
        has_voice = transcript.is_some(),
        "AI intake"
    );
    match st.ai.provider.intake(&ctx).await {
        Ok(reply) => Ok(finish(&cfg, reply, transcript, rounds)),
        Err(e) => {
            tracing::warn!(error = %e, provider = st.ai.provider.name(), "AI intake failed; using fallback");
            let p = rules::fallback_problem(&cfg, ctx.category_hint, &ctx.customer_text());
            Ok(ready(&cfg, p, transcript))
        }
    }
}

pub const FALLBACK_KEEP_LEVEL: &str = "We couldn't re-check the level right now, so it stays the same. It is only an estimate: technicians can still quote their own price in the app.";

/// `POST /ai/confirm`
pub async fn confirm(
    st: &AppState,
    user_id: Uuid,
    body: ConfirmBody,
) -> AppResult<ConfirmResponse> {
    let cfg = st.ai.cfg.clone();
    check_text(body.edited_text.as_deref())?;
    check_text(body.customer_note.as_deref())?;
    let problem = rules::normalize(body.problem, &cfg);
    let tier = |p: &Problem| cfg.price_tier(p.complexity_level);
    match body.customer_action {
        CustomerAction::Agree => Ok(ConfirmResponse::Confirmed {
            price_tier: tier(&problem),
            final_problem: problem,
        }),
        action => {
            let edited = body
                .edited_text
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty());
            if action == CustomerAction::Edit && edited.is_none() {
                return Err(AppError::validation("edited_text is required for edit"));
            }
            rate_limit(st, user_id).await?;
            let ctx = ReassessContext {
                cfg: &cfg,
                problem: &problem,
                action,
                edited_text: edited,
                customer_note: body.customer_note.as_deref().map(str::trim),
            };
            let (p, explanation) = match st.ai.provider.reassess(&ctx).await {
                Ok(r) => (rules::normalize(r.problem, &cfg), r.explanation),
                Err(e) => {
                    tracing::warn!(error = %e, provider = st.ai.provider.name(), "AI reassess failed; using fallback");
                    let mut p = problem.clone();
                    let explanation = match (action, edited) {
                        (CustomerAction::Edit, Some(text)) => {
                            p.problem_statement = rules::truncate(text, 1500);
                            p.customer_facing_summary = rules::truncate(text, 1500);
                            if rules::safety_hit(&cfg, text) {
                                p.safety_flag = SafetyFlag::Warning;
                            }
                            None
                        }
                        _ => Some(FALLBACK_KEEP_LEVEL.to_string()),
                    };
                    (rules::normalize(p, &cfg), explanation)
                }
            };
            let explanation = explanation
                .map(|e| rules::truncate(&e, 600))
                .filter(|e| !e.is_empty());
            Ok(ConfirmResponse::ReadyForConfirmation {
                price_tier: tier(&p),
                problem: p,
                explanation,
            })
        }
    }
}

/// Validate a confirmed intake sent with `POST /requests`: re-apply the rules, require a
/// supported category equal to the request's trade, and recompute the price tier.
pub fn validate_for_request(
    cfg: &AiConfig,
    intake: AiIntake,
    trade_slug: &str,
) -> AppResult<AiIntake> {
    let problem = rules::normalize(intake.problem, cfg);
    if !is_supported(&problem) {
        return Err(AppError::validation(
            "this problem is outside the services we offer",
        ));
    }
    if problem.category != trade_slug {
        return Err(AppError::validation(
            "trade_slug must equal ai_intake.problem.category",
        ));
    }
    let price_tier = cfg.price_tier(problem.complexity_level);
    Ok(AiIntake {
        problem,
        price_tier,
    })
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
