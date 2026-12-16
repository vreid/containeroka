//! Post-generation prompt repair, validation, retry guidance, and constraint enforcement.

use std::sync::LazyLock;

use regex::Regex;
use std::fmt::Write as _;

pub(crate) const MAX_PROMPT_ATTEMPTS: u8 = 3;
pub(crate) const PHONE_CONSTRAINT: &str =
    "No phone or camera is held in her hand or visible in the frame.";
pub(crate) const UNDERWEAR_CONSTRAINT: &str = "Any underwear stays intact, opaque, and fully covering, with no holes, cutouts, rips, tears, or pulled-aside fabric; if a hand is between her thighs, it rests on the outside of the fabric.";

const UNDERWEAR_WORDS: &str = r"(panties|underwear|briefs|knickers|lingerie|fabric)";
const HOLE_TERMS: &str = r"(?:holes?|cut-?outs?|ripped|rips?|torn|tears?|crotchless|open\s+crotch|sheer|transparent|see-through|pulled\s+aside)";

const VISIBLE_CAMERA_REGEXP: &str = r"(?i)\b(?:camera|dslr|camcorder)\b[^.]{0,60}\b(?:in\s+(?:her|his|their|the)\s+hands?|held|holding|visible|in\s+front\s+of\s+(?:her|the))\b|\b(?:holds?|holding|held)\s+(?:the\s+|a\s+|her\s+)?(?:camera|dslr|camcorder)\b";
const PULLED_ASIDE_REGEXP: &str = r"(?i)\b(?:panties|underwear|briefs|knickers|lingerie)\b[^.]{0,40}\bpulled\s+aside\b|\bpulled\s+aside\b[^.]{0,40}\b(?:panties|underwear|briefs|knickers|lingerie)\b";
const UNDERWEAR_OUTSIDE_REGEXP: &str = r"(?i)\b(?:outside|over\s+the\s+fabric|over\s+her\s+panties|over\s+the\s+panties|intact|opaque|fully\s+covering)\b";
const PARTNER_BODY_REGEXP: &str = r"(?i)\b(?:his|a\s+man['’]?s|the\s+man['’]?s|another\s+person['’]?s|someone\s+else['’]?s|the\s+viewer['’]?s|oppa['’]?s)\s+(?:fingers?|hand|hands|arm|arms|chest|lap|torso|leg|legs|thigh|thighs|knees?|hips?|waist|face|eyes|hair|shoulder|shoulders|body|skin|mouth|back|cock|dick)\b|\b(?:straddles?|straddling|on\s+top\s+of|beneath|under)\s+(?:him|a\s+man|the\s+man|another\s+person)\b|\b(?:a\s+man|another\s+person|someone\s+else)\s+(?:lies|is|sits|kneels)\s+(?:beneath|under|below)\s+her\b|\bhis\s+body\s+(?:is\s+)?(?:visible|beneath|under)\b";
const CAMERA_PROP_REGEXP: &str = r"(?i)\b(?:straddles?|straddling|gripping|grips|holds?|holding|grinds?\s+against|grinding\s+against|rides?|riding|braces?\s+against|presses?\s+against)\s+(?:\w+\s+){0,3}(?:camera|dslr|lens|tripod|camcorder)\b|\bsits?\s+(?:directly\s+)?on\s+(?:the\s+|a\s+)?(?:camera|dslr|lens|tripod)\b|\bknees?\s+(?:planted\s+)?on\s+either\s+side\s+of\s+(?:the\s+|a\s+)?(?:camera|dslr|lens|tripod|camcorder)\b|\b(?:camera|dslr|lens|tripod|camcorder)\b[^.]{0,40}\b(?:between\s+her\s+(?:legs|thighs)|under\s+her|in\s+her\s+hands?|against\s+her\s+(?:hip|thigh|pussy|crotch|chest)|in\s+front\s+of\s+her\s+legs)\b";

static PHONE_MENTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:phone|smartphone|iphone)\b").unwrap());
static NEGATIVE_PHONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:no|without|zero)\s+(?:a\s+|any\s+|visible\s+)?(?:phone|smartphone|iphone)\b",
    )
    .unwrap()
});
static SENSOR_PHONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:phone|smartphone)[- ](?:sensor|camera)\b").unwrap());
static VISIBLE_CAMERA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(VISIBLE_CAMERA_REGEXP).unwrap());
static SELFIE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bselfie\b").unwrap());
static ARM_LENGTH_SELFIE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\barm['’]?s?[- ]?length\s+selfie\b").unwrap());
static MIRROR_SELFIE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bmirror\s+selfie\b").unwrap());
static THROUGH_UNDERWEAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\bthrough\s+(?:her|the|a|an)\s+{UNDERWEAR_WORDS}\b"
    ))
    .unwrap()
});
static INSIDE_UNDERWEAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:inside|under|beneath)\s+(?:her|the|a|an)\s+{UNDERWEAR_WORDS}\b"
    ))
    .unwrap()
});
static PULLED_ASIDE: LazyLock<Regex> = LazyLock::new(|| Regex::new(PULLED_ASIDE_REGEXP).unwrap());
static UNDERWEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)\b{UNDERWEAR_WORDS}\b")).unwrap());
static HAND_BETWEEN_LEGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bhand\b[^.]{0,80}\bbetween\b[^.]{0,40}\b(?:thighs|legs)\b").unwrap()
});
static UNDERWEAR_OUTSIDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(UNDERWEAR_OUTSIDE_REGEXP).unwrap());
static HOLE_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?i)\b{HOLE_TERMS}\b")).unwrap());
static PARTNER_BODY: LazyLock<Regex> = LazyLock::new(|| Regex::new(PARTNER_BODY_REGEXP).unwrap());
static CAMERA_PROP: LazyLock<Regex> = LazyLock::new(|| Regex::new(CAMERA_PROP_REGEXP).unwrap());
static NEGATIVE_CAMERA_PROP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:no|never|not)\s+(?:a\s+|any\s+)?(?:camera|dslr|phone|lens|tripod)\b[^.]{0,60}\b(?:prop|straddl|grind|held|visible|touched)\b").unwrap()
});
static NEGATIVE_CAMERA_VISIBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:no|never|without|zero)\s+(?:a\s+|any\s+|visible\s+)?(?:camera|dslr|lens|tripod)\b[^.]{0,40}\b(?:is\s+)?(?:visible|in\s+frame|in\s+sight|shown)\b|\bno\s+visible\s+(?:camera|dslr|lens|tripod)\b").unwrap()
});
static NEGATIVE_PARTNER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:no|never|without|zero)\s+(?:a\s+|any\s+)?(?:partner|second\s+person|other\s+person|man|body\s+part|other\s+body)\b[^.]*").unwrap()
});
static NEGATIVE_HOLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)\b(?:no|without|zero)\s+{HOLE_TERMS}(?:\s*(?:,|or|and|/)\s*{HOLE_TERMS})*"
    ))
    .unwrap()
});
static HAIR_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:dark|black|brown|blonde|copper|red|ginger|auburn|silver|gray|grey|pink|blue|green|purple|platinum|white)\s+(?:hair|bob|curls?|waves?|locks?|tresses)\b",
    )
    .unwrap()
});
static HAIR_STYLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:short|long|medium|shoulder[- ]length|chin[- ]length|wavy|curly|straight|sleek|layered|braided|pixie|bob|tousled)\s+(?:hair|cut|bob|curls?|waves?|locks?|tresses)\b|\b(?:pixie|bob)\s+cut\b|\bhairstyle\b|\bhaircut\b|\bbangs?\b|\bfringe\b",
    )
    .unwrap()
});
static EYE_COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:blue|brown|green|hazel|gray|grey|black|amber|red|violet)\s+eyes\b")
        .unwrap()
});
static IDENTITY_BOILERPLATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:young|adult)\s+(?:korean\s+)?woman\b|\b22[- ]year[- ]old\b|\bkorean\s+woman\b",
    )
    .unwrap()
});
static NEGATIVE_HAIR_EYE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:no|never|without|zero)\s+(?:specific\s+|any\s+)?(?:hair|eye)\s+(?:colou?r|description)\b[^.]*",
    )
    .unwrap()
});
static CAMERA_STORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:(?:camera|phone|device|smartphone|dslr)\b[^.]{0,60}\b(?:propped|timer|self[- ]timer|webcam|dresser|shelf|stool|tripod|chair|table|nightstand|wardrobe|sill|mirror)|\b(?:mirror\s+reflection|mirror\s+portrait|candid\s+(?:friend\s+)?snapshot|candid\s+friend|webcam\b|timer\b))",
    )
    .unwrap()
});

pub(crate) fn validate_generated_prompt(prompt: &str) -> Vec<String> {
    let mut issues = Vec::new();
    let cleaned = strip_enforced_constraints(prompt);

    if prompt_has_visible_device(&cleaned) {
        issues.push(
            "a phone or camera is held or visible, or the prompt still says selfie".to_owned(),
        );
    }
    if THROUGH_UNDERWEAR.is_match(&cleaned) || INSIDE_UNDERWEAR.is_match(&cleaned) {
        issues.push("a hand or action is described inside or through underwear fabric".to_owned());
    }
    if PULLED_ASIDE.is_match(&cleaned) {
        issues.push("underwear is described as pulled aside".to_owned());
    }
    if UNDERWEAR.is_match(&cleaned)
        && HAND_BETWEEN_LEGS.is_match(&cleaned)
        && !UNDERWEAR_OUTSIDE.is_match(&cleaned)
    {
        issues.push(
            "a hand between her thighs must rest on the outside of intact underwear".to_owned(),
        );
    }
    if UNDERWEAR.is_match(&cleaned) && prompt_has_positive_underwear_hole(&cleaned) {
        issues.push(
            "underwear is described with a hole, cutout, rip, or transparent fabric".to_owned(),
        );
    }
    if prompt_has_partner_body(&cleaned) {
        issues.push(
            "another person's body or body part is described in frame or implied touching her"
                .to_owned(),
        );
    }
    if prompt_has_camera_prop(&cleaned) {
        issues.push("a camera, lens, or tripod is described as a prop she holds, straddles, or interacts with".to_owned());
    }
    if prompt_has_identity_override(&cleaned) {
        issues.push(
            "the prompt names a hair colour, eye colour, or identity boilerplate instead of relying on the reference image"
                .to_owned(),
        );
    }
    if !CAMERA_STORY.is_match(&cleaned) {
        issues.push("the prompt is missing a believable camera story and placement".to_owned());
    }

    issues
}

fn strip_enforced_constraints(prompt: &str) -> String {
    prompt
        .replace(PHONE_CONSTRAINT, "")
        .replace(UNDERWEAR_CONSTRAINT, "")
}

fn prompt_has_visible_device(prompt: &str) -> bool {
    if SELFIE.is_match(prompt) {
        return true;
    }
    let mut cleaned = NEGATIVE_PHONE.replace_all(prompt, " ").into_owned();
    cleaned = NEGATIVE_CAMERA_VISIBLE
        .replace_all(&cleaned, " ")
        .into_owned();
    cleaned = SENSOR_PHONE.replace_all(&cleaned, " ").into_owned();
    if PHONE_MENTION.is_match(&cleaned) {
        return true;
    }
    VISIBLE_CAMERA.is_match(&cleaned)
}

fn prompt_has_positive_underwear_hole(prompt: &str) -> bool {
    let cleaned = NEGATIVE_HOLE.replace_all(prompt, " ");
    HOLE_WORD.is_match(&cleaned)
}

fn prompt_has_partner_body(prompt: &str) -> bool {
    let cleaned = NEGATIVE_PARTNER.replace_all(prompt, " ");
    PARTNER_BODY.is_match(&cleaned)
}

fn prompt_has_camera_prop(prompt: &str) -> bool {
    let cleaned = NEGATIVE_CAMERA_PROP.replace_all(prompt, " ");
    CAMERA_PROP.is_match(&cleaned)
}

fn prompt_has_identity_override(prompt: &str) -> bool {
    let cleaned = NEGATIVE_HAIR_EYE.replace_all(prompt, " ");
    HAIR_COLOR.is_match(&cleaned)
        || HAIR_STYLE.is_match(&cleaned)
        || EYE_COLOR.is_match(&cleaned)
        || IDENTITY_BOILERPLATE.is_match(&cleaned)
}

pub(crate) fn repair_prompt(prompt: &str) -> String {
    let mut out = prompt.trim().to_owned();
    out = ARM_LENGTH_SELFIE
        .replace_all(&out, "intimate candid snapshot")
        .into_owned();
    out = MIRROR_SELFIE
        .replace_all(&out, "mirror reflection portrait")
        .into_owned();
    out = SELFIE.replace_all(&out, "candid snapshot").into_owned();
    out = THROUGH_UNDERWEAR
        .replace_all(&out, "over the outside of her intact opaque $1")
        .into_owned();
    out = INSIDE_UNDERWEAR
        .replace_all(&out, "over the outside of her intact opaque $1")
        .into_owned();
    out = PULLED_ASIDE
        .replace_all(&out, "left in place and fully covering")
        .into_owned();
    out
}

pub(crate) fn enforce_prompt_constraints(prompt: &str) -> String {
    let mut out = prompt.trim().to_owned();
    let lower = out.to_lowercase();
    if UNDERWEAR.is_match(&out)
        && !undressed_mention(&out)
        && !lower.contains("intact, opaque, and fully covering")
        && !lower.contains("intact opaque")
        && !lower.contains("fully covering")
    {
        out = append_sentence(&out, UNDERWEAR_CONSTRAINT);
    }
    out
}

fn undressed_mention(prompt: &str) -> bool {
    let lower = prompt.to_lowercase();
    lower.contains("naked") || lower.contains("nude") || lower.contains("topless")
}

fn append_sentence(prompt: &str, sentence: &str) -> String {
    let mut out = prompt.trim().to_owned();
    if out.is_empty() {
        return sentence.to_owned();
    }
    if !(out.ends_with('.') || out.ends_with('!') || out.ends_with('?')) {
        out.push('.');
    }
    out.push(' ');
    out.push_str(sentence);
    out
}

pub(crate) fn prompt_correction_message(issues: &[String]) -> String {
    let mut b = String::new();
    let _ = writeln!(b, "Your previous JSON prompt has problems:");
    for issue in issues {
        let _ = writeln!(b, "- {issue}");
    }
    b.push_str("\nRewrite the JSON object and fix every problem. ");
    b.push_str("Neroka's request is a general mood, not a literal shot list: ");
    b.push_str("adapt it naturally instead of copying every word. ");
    b.push_str("Never use the word selfie. Never put a phone, smartphone, or camera in her hand ");
    b.push_str(
        "or anywhere visible in the frame; use a camera propped on furniture with a timer, ",
    );
    b.push_str("a laptop webcam, or a candid friend snapshot, and crop the device out of any ");
    b.push_str(
        "mirror shot. If underwear appears, it must stay intact, opaque, and fully covering ",
    );
    b.push_str(
        "with no holes, cutouts, rips, tears, or pulled-aside fabric; if a hand is between ",
    );
    b.push_str(
        "her thighs, it must rest on the outside of the fabric, never through or inside it. ",
    );
    b.push_str("Keep the portrait strictly solo: only Neroka appears, with no partner, ");
    b.push_str("no hands/arms/chest/legs from another person, and no implied second body. ");
    b.push_str("Never make a camera, DSLR, lens, or tripod a prop she straddles, grinds on, ");
    b.push_str("holds, or touches; the camera story is only a sentence about where the ");
    b.push_str("camera is placed, cropped out of frame. ");
    b.push_str(
        "Keep the identity rules and the requested mood intact. Return only the JSON object.",
    );
    b
}
