//! Deterministic rules applied around the model: language and keyword detection, output
//! normalisation (enforcing the complexity rules), and the fallback when the model fails.

use super::{
    config::{AiConfig, CategoryConfig, IssueType, Lang, UNKNOWN_ISSUE, UNSUPPORTED},
    types::{Confidence, PossibleCause, Problem, SafetyFlag},
};

pub const DEFAULT_SAFETY_NOTE: &str =
    "Switch off the power at the main switch and don't touch the unit until a technician checks it.";
pub const AI_UNAVAILABLE: &str =
    "AI analysis was unavailable; the technician should confirm the problem on site.";

/// Words that mark Roman Urdu when written in Latin script.
const ROMAN_URDU_MARKERS: [&str; 24] = [
    "hai", "hain", "nahi", "nahin", "raha", "rahi", "rahe", "kya", "mera", "meri", "mere", "ho",
    "gaya", "gayi", "kar", "karta", "karti", "se", "ka", "ki", "ke", "bhi", "aur", "lekin",
];

/// Devanagari (Hindi script), which KAAMSET never shows.
pub fn has_devanagari(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{0900}'..='\u{097F}').contains(&c) || ('\u{A8E0}'..='\u{A8FF}').contains(&c))
}

pub fn intake_uses_devanagari(out: &super::llm::ModelIntake) -> bool {
    out.question.as_deref().is_some_and(has_devanagari)
        || out.quick_replies.iter().any(|q| has_devanagari(q))
        || has_devanagari(&out.problem.customer_facing_summary)
        || has_devanagari(&out.problem.title)
        || has_devanagari(&out.problem.problem_statement)
}

pub fn reassess_uses_devanagari(out: &super::llm::ModelReassess) -> bool {
    out.explanation.as_deref().is_some_and(has_devanagari)
        || has_devanagari(&out.problem.customer_facing_summary)
        || has_devanagari(&out.problem.title)
        || has_devanagari(&out.problem.problem_statement)
}

/// Detect the customer's language from their text.
pub fn detect_lang(text: &str) -> Lang {
    // Hindi script is treated as spoken Urdu, answered in Roman Urdu (never in Hindi).
    if has_devanagari(text) {
        return Lang::RomanUr;
    }
    if text
        .chars()
        .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{0750}'..='\u{077F}').contains(&c))
    {
        return Lang::Ur;
    }
    let lower = text.to_lowercase();
    let hits = words(&lower)
        .filter(|w| ROMAN_URDU_MARKERS.contains(w))
        .count();
    if hits >= 2 {
        Lang::RomanUr
    } else {
        Lang::En
    }
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Phrase match on lowercase text: multi-word phrases by substring, single words by whole word.
pub fn has_keyword(lower: &str, kw: &str) -> bool {
    let kw = kw.to_lowercase();
    if kw.contains(' ') || kw.contains('.') {
        lower.contains(&kw)
    } else {
        words(lower).any(|w| w == kw)
    }
}

fn hits(lower: &str, kws: &[String]) -> usize {
    kws.iter().filter(|k| has_keyword(lower, k)).count()
}

/// The category whose keywords match best, if any.
pub fn detect_category<'a>(cfg: &'a AiConfig, text: &str) -> Option<&'a CategoryConfig> {
    let lower = text.to_lowercase();
    cfg.categories
        .iter()
        .filter_map(|c| {
            // A category needs at least one of its own keywords; issue words alone
            // ("broken", "leaking") are too generic.
            let own = hits(&lower, &c.keywords);
            let issue_hits: usize = c
                .issue_types
                .iter()
                .map(|i| hits(&lower, &i.keywords))
                .sum();
            (own > 0).then_some((c, own * 2 + issue_hits))
        })
        .max_by_key(|(_, n)| *n)
        .map(|(c, _)| c)
}

pub fn detect_issue<'a>(cat: &'a CategoryConfig, text: &str) -> Option<&'a IssueType> {
    let lower = text.to_lowercase();
    cat.issue_types
        .iter()
        .map(|i| (i, hits(&lower, &i.keywords)))
        .filter(|(_, n)| *n > 0)
        .max_by_key(|(_, n)| *n)
        .map(|(i, _)| i)
}

/// Any safety trigger from any category.
pub fn safety_hit(cfg: &AiConfig, text: &str) -> bool {
    let lower = text.to_lowercase();
    cfg.categories
        .iter()
        .any(|c| c.safety_triggers.iter().any(|t| has_keyword(&lower, t)))
}

pub fn truncate(s: &str, max_chars: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn clean_list(v: Vec<String>, max_items: usize, max_chars: usize) -> Vec<String> {
    v.into_iter()
        .map(|s| truncate(&s, max_chars))
        .filter(|s| !s.is_empty())
        .take(max_items)
        .collect()
}

fn clean_opt(s: Option<String>, max_chars: usize) -> Option<String> {
    s.map(|v| truncate(&v, max_chars)).filter(|v| !v.is_empty())
}

/// Sanitize a problem and enforce the complexity rules:
/// unknown category -> `unsupported`; unknown issue -> `unknown`; level clamped to 1..4;
/// safety warning, low confidence or unsupported -> level 4.
pub fn normalize(mut p: Problem, cfg: &AiConfig) -> Problem {
    p.title = truncate(&p.title, 120);
    p.problem_statement = truncate(&p.problem_statement, 1500);
    p.customer_facing_summary = truncate(&p.customer_facing_summary, 1500);
    p.complexity_reason = truncate(&p.complexity_reason, 600);
    p.observations = clean_list(p.observations, 8, 300);
    p.open_questions = clean_list(p.open_questions, 6, 300);
    p.possible_causes = p
        .possible_causes
        .into_iter()
        .map(|c| PossibleCause {
            cause: truncate(&c.cause, 200),
            likelihood: c.likelihood,
        })
        .filter(|c| !c.cause.is_empty())
        .take(6)
        .collect();
    p.media_notes = clean_opt(p.media_notes, 600);
    p.safety_note = clean_opt(p.safety_note, 400);
    if p.title.is_empty() {
        p.title = "Problem description".into();
    }

    p.category = p.category.trim().to_lowercase();
    let cat = cfg.category(&p.category);
    if cat.is_none() {
        p.category = UNSUPPORTED.into();
    }
    p.issue_type = match cat {
        Some(c) if c.issue_types.iter().any(|i| i.key == p.issue_type) => p.issue_type,
        _ => UNKNOWN_ISSUE.into(),
    };
    p.complexity_level = p.complexity_level.clamp(1, 4);
    if p.safety_flag == SafetyFlag::Warning {
        p.complexity_level = 4;
        if p.safety_note.is_none() {
            p.safety_note = Some(DEFAULT_SAFETY_NOTE.into());
        }
    } else {
        p.safety_note = None;
    }
    if p.confidence == Confidence::Low || p.category == UNSUPPORTED {
        p.complexity_level = 4;
    }
    p
}

/// Minimal problem built from the raw customer text when the model is unavailable:
/// level 4, low confidence, and an open question saying so.
pub fn fallback_problem(
    cfg: &AiConfig,
    category_hint: Option<&str>,
    customer_text: &str,
) -> Problem {
    let text = customer_text.trim();
    let category = category_hint
        .filter(|h| cfg.category(h).is_some())
        .map(str::to_string)
        .or_else(|| detect_category(cfg, text).map(|c| c.slug.clone()))
        .unwrap_or_else(|| UNSUPPORTED.to_string());
    let title = if text.is_empty() {
        "Problem description".to_string()
    } else {
        truncate(text.lines().next().unwrap_or(text), 80)
    };
    let statement = if text.is_empty() {
        "The customer sent photos or a voice note. A technician should inspect to understand the problem.".to_string()
    } else {
        format!(
            "Customer's description: \"{}\". A technician should inspect to confirm the problem.",
            truncate(text, 1200)
        )
    };
    let safety = safety_hit(cfg, text);
    normalize(
        Problem {
            title,
            problem_statement: statement,
            customer_facing_summary: truncate(text, 1500),
            category,
            issue_type: UNKNOWN_ISSUE.into(),
            observations: vec![],
            possible_causes: vec![],
            complexity_level: 4,
            complexity_reason: "Automatic analysis was not available, so a technician needs to inspect before pricing.".into(),
            confidence: Confidence::Low,
            safety_flag: if safety { SafetyFlag::Warning } else { SafetyFlag::None },
            safety_note: None,
            open_questions: vec![AI_UNAVAILABLE.into()],
            media_notes: None,
        },
        cfg,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::types::Likelihood;

    fn cfg() -> AiConfig {
        AiConfig::embedded().expect("cfg")
    }

    fn problem() -> Problem {
        Problem {
            title: "AC not cooling".into(),
            problem_statement: "x".into(),
            customer_facing_summary: "x".into(),
            category: "ac".into(),
            issue_type: "not_cooling".into(),
            observations: vec![],
            possible_causes: vec![PossibleCause {
                cause: "Dirty filter".into(),
                likelihood: Likelihood::MoreLikely,
            }],
            complexity_level: 2,
            complexity_reason: "r".into(),
            confidence: Confidence::Medium,
            safety_flag: SafetyFlag::None,
            safety_note: Some("ignored".into()),
            open_questions: vec![],
            media_notes: None,
        }
    }

    #[test]
    fn devanagari_is_never_hindi() {
        assert!(has_devanagari("\u{090F}\u{0938}\u{0940} \u{0920}\u{0902}\u{0921}\u{093E} \u{0928}\u{0939}\u{0940}\u{0902}"));
        assert!(!has_devanagari(
            "AC chal raha hai lekin thandak nahi de raha"
        ));
        assert!(!has_devanagari("\u{0627}\u{06D2} \u{0633}\u{06CC}"));
        // Hindi input is answered in Roman Urdu.
        assert_eq!(detect_lang("\u{090F}\u{0938}\u{0940} \u{0920}\u{0902}\u{0921}\u{093E} \u{0928}\u{0939}\u{0940}\u{0902}"), Lang::RomanUr);
    }

    #[test]
    fn languages() {
        assert_eq!(detect_lang("My AC is running but not cooling"), Lang::En);
        assert_eq!(
            detect_lang("AC chal raha hai lekin thandak nahi de raha"),
            Lang::RomanUr
        );
        assert_eq!(detect_lang("اے سی ٹھنڈا نہیں کر رہا"), Lang::Ur);
    }

    #[test]
    fn categories_and_issues() {
        let cfg = cfg();
        assert_eq!(
            detect_category(&cfg, "My AC is not cooling").map(|c| c.slug.as_str()),
            Some("ac")
        );
        assert_eq!(
            detect_category(&cfg, "Fix my car please").map(|c| c.slug.as_str()),
            Some("mechanic")
        );
        assert_eq!(
            detect_category(&cfg, "kitchen tap is leaking").map(|c| c.slug.as_str()),
            Some("plumber")
        );
        assert!(detect_category(&cfg, "my laptop screen is broken").is_none());
        let ac = cfg.category("ac").expect("ac");
        assert_eq!(
            detect_issue(ac, "thandak nahi de raha").map(|i| i.key.as_str()),
            Some("not_cooling")
        );
        assert!(safety_hit(&cfg, "there is a burning smell and sparks"));
        assert!(!safety_hit(&cfg, "not cooling at all"));
    }

    #[test]
    fn normalize_enforces_rules() {
        let cfg = cfg();
        let p = normalize(problem(), &cfg);
        assert_eq!(p.complexity_level, 2);
        assert_eq!(p.safety_note, None, "no note without a warning");

        let mut w = problem();
        w.safety_flag = SafetyFlag::Warning;
        w.safety_note = None;
        let w = normalize(w, &cfg);
        assert_eq!(w.complexity_level, 4, "safety warning means level 4");
        assert_eq!(w.safety_note.as_deref(), Some(DEFAULT_SAFETY_NOTE));

        let mut low = problem();
        low.confidence = Confidence::Low;
        assert_eq!(
            normalize(low, &cfg).complexity_level,
            4,
            "low confidence means level 4"
        );

        let mut odd = problem();
        odd.category = "spaceship".into();
        odd.issue_type = "warp".into();
        odd.complexity_level = 9;
        let odd = normalize(odd, &cfg);
        assert_eq!(
            (
                odd.category.as_str(),
                odd.issue_type.as_str(),
                odd.complexity_level
            ),
            ("unsupported", "unknown", 4)
        );

        let mut zero = problem();
        zero.complexity_level = 0;
        zero.issue_type = "noise".into();
        let zero = normalize(zero, &cfg);
        assert_eq!(
            (zero.complexity_level, zero.issue_type.as_str()),
            (1, "noise")
        );
    }

    #[test]
    fn fallback_is_level_4_low_confidence() {
        let cfg = cfg();
        let p = fallback_problem(&cfg, None, "My AC is running but not cooling");
        assert_eq!(p.category, "ac");
        assert_eq!(p.complexity_level, 4);
        assert_eq!(p.confidence, Confidence::Low);
        assert_eq!(p.open_questions, vec![AI_UNAVAILABLE.to_string()]);
        assert!(p.problem_statement.contains("not cooling"));
        let p = fallback_problem(&cfg, Some("plumber"), "");
        assert_eq!(p.category, "plumber");
        assert_eq!(
            fallback_problem(&cfg, None, "laptop broken").category,
            "unsupported"
        );
    }
}
