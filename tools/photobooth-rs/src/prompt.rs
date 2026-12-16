//! Prompt model contract, ratio normalization, and expression fallback pool.

use anyhow::{Result, anyhow, bail};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

pub(crate) const DEFAULT_RATIO: &str = "3:4";
pub(crate) const RATIO_SQUARE: &str = "1:1";
pub(crate) const RATIO_WIDE: &str = "16:9";
pub(crate) const RATIO_TALL: &str = "9:16";
pub(crate) const RATIO_LAND: &str = "3:2";
pub(crate) const RATIO_PORTRAIT: &str = "2:3";
pub(crate) const RATIO_STD: &str = "4:3";
pub(crate) const RATIO_VERT: &str = "3:4";
const PROMPT_ERR_BODY_LIMIT: usize = 500;

pub(crate) const PREDEFINED_EXPRESSIONS: &[&str] = &[
    "cold, dignified and arrogant, piercing gaze, no smile, quiet intensity",
    "calm neutral stare, closed lips, steady direct eye contact",
    "calm and spent, lips closed, dazed afterglow",
    "warm playful genuinely happy soft-eyed smile",
    "genuine laugh, head slightly tilted, eyes crinkled, open smile",
    "gentle warm smile, soft happy expression",
    "tired but happy night-shift half-smile",
    "faint knowing smile, like she knows exactly what she is doing",
    "soft pouty expression, lower lip slightly out, eyes a little wider, gentle gaze",
    "annoyed, longing and slightly stubborn pout, soft pouty lip",
    "slight playful pout with mouth closed, barely out tongue-tip aegyo",
    "mischievous bratty and teasing smirk, one eyebrow slightly raised",
    "smug closed-lip smile, one eyebrow raised, direct confident gaze",
    "playful smirk with tongue, little-devil energy",
    "heavy-lidded half-smirk, I know exactly what this is doing to you",
    "heavy-lidded eyes, lips slightly parted, subtle half-smile, sultry",
    "sleepy teasing half-smile, warm heavy-lidded eyes",
    "winking playful, one eye closed, playful grin",
    "curious head tilt, eyebrows slightly raised, soft curious look",
    "surprised, eyes wide, mouth slightly open, cute startled expression",
    "wide eyes, open mouth, delighted shock",
    "humming, eyes closed, happy relaxed face",
    "unimpressed and arrogant, bored stare, one eyebrow arched",
];

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct PromptPlan {
    pub(crate) prompt: String,
    #[serde(rename = "aspect_ratio", default)]
    pub(crate) aspect: String,
    #[serde(default)]
    pub(crate) expression: String,
    #[serde(default)]
    pub(crate) refs: Vec<String>,
    #[serde(skip)]
    pub(crate) attempts: u8,
    #[serde(skip)]
    pub(crate) reasoning: Vec<PromptTrace>,
}

pub(crate) type PromptTrace = crate::execute::PromptTraceOut;

pub(crate) fn ratio_or_default(ratio: &str) -> String {
    let ratio = ratio.trim();
    if ratio.is_empty() {
        DEFAULT_RATIO.to_owned()
    } else {
        ratio.to_owned()
    }
}

pub(crate) fn valid_ratio(ratio: &str) -> bool {
    matches!(
        ratio,
        RATIO_SQUARE
            | RATIO_WIDE
            | RATIO_TALL
            | RATIO_LAND
            | RATIO_PORTRAIT
            | RATIO_STD
            | RATIO_VERT
    )
}

static RATIO_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:1:1|16:9|9:16|3:2|2:3|4:3|3:4)\b").unwrap());
static ORIENTED_RATIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:vertical|horizontal|portrait|landscape)\s+(?:1:1|16:9|9:16|3:2|2:3|4:3|3:4)\b",
    )
    .unwrap()
});

pub(crate) fn normalize_prompt_ratio(prompt: &str, ratio: &str) -> String {
    let desired = desired_orientation(ratio);
    if desired.is_empty() {
        return RATIO_TOKEN.replace_all(prompt, ratio).into_owned();
    }
    let out = ORIENTED_RATIO.replace_all(prompt, format!("{desired} {ratio}").as_str());
    RATIO_TOKEN.replace_all(&out, ratio).into_owned()
}

fn desired_orientation(ratio: &str) -> &'static str {
    match ratio {
        RATIO_SQUARE => "square",
        RATIO_WIDE | RATIO_LAND | RATIO_STD => "horizontal",
        RATIO_TALL | RATIO_PORTRAIT | RATIO_VERT => "vertical",
        _ => "",
    }
}

pub(crate) fn parse_prompt_plan(raw: &str) -> Result<PromptPlan> {
    let mut cleaned = raw.trim().to_owned();
    cleaned = cleaned
        .strip_prefix("```json")
        .unwrap_or(&cleaned)
        .to_owned();
    cleaned = cleaned.strip_prefix("```").unwrap_or(&cleaned).to_owned();
    if let Some(idx) = cleaned.rfind("```") {
        cleaned.truncate(idx);
    }
    let mut cleaned = cleaned.trim().to_owned();
    if !cleaned.starts_with('{')
        && let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}'))
        && end > start
    {
        cleaned = cleaned[start..=end].to_owned();
    }

    let mut plan: PromptPlan = serde_json::from_str(&cleaned).map_err(|err| {
        anyhow!(
            "prompt model returned invalid JSON: {err} (raw: {})",
            crate::config::truncate(raw, PROMPT_ERR_BODY_LIMIT)
        )
    })?;

    plan.prompt = plan.prompt.trim().to_owned();
    if plan.prompt.is_empty() {
        bail!("prompt model returned empty prompt");
    }
    if !valid_ratio(&plan.aspect) {
        DEFAULT_RATIO.clone_into(&mut plan.aspect);
    }
    plan.expression = plan.expression.trim().to_owned();
    Ok(plan)
}

pub(crate) fn pick_random_expression() -> String {
    let idx = usize::try_from(fastrand::u64(0..PREDEFINED_EXPRESSIONS.len() as u64)).unwrap_or(0);
    PREDEFINED_EXPRESSIONS[idx].to_owned()
}
