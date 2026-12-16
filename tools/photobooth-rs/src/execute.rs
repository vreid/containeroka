//! End-to-end photobooth execution: prompt plan, retries, image generation, sidecar metadata.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

use crate::config::{
    CHAT_MODEL, DEFAULT_EFFORT, EXT_JPG, EXT_PNG, IMAGE_MODEL, PROVIDER_NANOGPT_LEGACY,
    load_api_key, nanogpt_base, post_json, provider_or_default, resolve_provider,
};
use crate::metadata::write_metadata_file;
use crate::modifiers::{
    Modifier, ModifierChosen, chosen_modifiers, load_modifier_catalog, pick_random_modifiers,
    render_modifier_block,
};
use crate::prompt::{
    PromptPlan, PromptTrace, RATIO_LAND, RATIO_PORTRAIT, RATIO_SQUARE, RATIO_STD, RATIO_TALL,
    RATIO_VERT, RATIO_WIDE, normalize_prompt_ratio, parse_prompt_plan, pick_random_expression,
    ratio_or_default,
};
use crate::prompt_validation::{
    MAX_PROMPT_ATTEMPTS, enforce_prompt_constraints, prompt_correction_message, repair_prompt,
    validate_generated_prompt,
};
use crate::prompts::{load_prompt_set, render_system_prompt, render_user_prompt};
use crate::refs::{RefAsset, data_url, load_refs, select_refs};

const FILE_MODE: u32 = 0o600;
const PROMPT_TEMPERATURE: f64 = 0.7;
const PROMPT_MAX_TOKENS: u32 = 8192;
const PROMPT_TIMEOUT: Duration = Duration::from_secs(240);
/// Image generation can take well over a minute through a VPN or busy
/// provider queue. The Go version sent image requests with no timeout; reqwest
/// defaults to 30s when unset, so make the limit explicit and generous.
const IMAGE_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_SLUG_LEN: usize = 32;

#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub(crate) request: String,
    pub(crate) out_dir: String,
    pub(crate) name: String,
    pub(crate) ratio: String,
    pub(crate) ref_ids: String,
    pub(crate) effort: String,
    pub(crate) provider: String,
    pub(crate) metadata_dir: Option<String>,
    pub(crate) prompts_dir: Option<String>,
    pub(crate) expression: String,
    pub(crate) random_expression: bool,
    pub(crate) dry_run: bool,
    pub(crate) json_output: bool,
    pub(crate) no_modifiers: bool,
    pub(crate) modifier_min: i64,
    pub(crate) modifier_max: i64,
    pub(crate) n: u32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ResultData {
    pub(crate) request: String,
    pub(crate) prompt: String,
    pub(crate) expression: String,
    pub(crate) aspect_ratio: String,
    pub(crate) refs: Vec<String>,
    pub(crate) image_model: String,
    pub(crate) prompt_model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) image_path: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) image_paths: Vec<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub(crate) cost_usd: f64,
    #[serde(skip_serializing_if = "is_false")]
    pub(crate) dry_run: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) request_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) effort: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) provider: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) modifiers: Vec<ModifierChosen>,
    #[serde(skip_serializing_if = "is_zero_u8")]
    pub(crate) prompt_attempts: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) prompt_reasoning: Vec<PromptTraceOut>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PromptTraceOut {
    pub(crate) attempt: u8,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) reasoning: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) issues: Vec<String>,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}
fn is_zero_u8(value: &u8) -> bool {
    *value == 0
}
fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Serialize)]
struct ChatMessageOut {
    role: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessageOut>,
    temperature: f64,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatMessageIn {
    #[serde(default)]
    content: String,
    #[serde(default)]
    reasoning: String,
    #[serde(default)]
    reasoning_content: String,
}

#[derive(Debug, Deserialize)]
struct ChatChoice {
    message: ChatMessageIn,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    #[serde(default)]
    choices: Vec<ChatChoice>,
}

#[derive(Debug, Serialize)]
struct ImageRequest {
    model: String,
    prompt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    resolution: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    aspect_ratio: String,
    #[serde(skip_serializing_if = "is_zero_u32")]
    n_images: u32,
    #[serde(skip_serializing_if = "is_zero_u32")]
    n: u32,
    #[serde(skip_serializing_if = "is_false")]
    show_explicit_content: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    image_data_urls: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    input_references: Vec<InputReference>,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

#[derive(Debug, Serialize)]
struct InputReference {
    r#type: String,
    image_url: InputImageUrl,
}

#[derive(Debug, Serialize)]
struct InputImageUrl {
    url: String,
}

#[derive(Debug, Deserialize)]
struct ImageResponse {
    #[serde(default)]
    data: Vec<ImageDatum>,
    #[serde(default)]
    cost: f64,
    #[serde(rename = "requestId", default)]
    request_id: String,
}

#[derive(Debug, Deserialize)]
struct ImageDatum {
    #[serde(default)]
    b64_json: String,
}

struct Prepared {
    refs_all: Vec<RefAsset>,
    refs: Vec<RefAsset>,
    provider: String,
    key: String,
    prompts: crate::prompts::PromptSet,
    effort: String,
    expression: String,
    modifiers: Vec<Modifier>,
}

pub(crate) fn execute(opts: &Options) -> Result<ResultData> {
    let prep = prepare(opts)?;
    let plan = write_prompt(
        &prep.key,
        &opts.request,
        &prep.expression,
        &prep.refs_all,
        &prep.prompts,
        &prep.effort,
        &prep.modifiers,
    )?;
    let (mut res, selected) = build_result(opts, &prep, &plan)?;

    if opts.dry_run {
        write_sidecar(opts, &opts.name_or_default(&res.request), &res)?;
        return Ok(res);
    }

    generate_images(opts, &prep.key, &selected, &mut res)?;
    Ok(res)
}

impl Options {
    fn name_or_default(&self, request: &str) -> String {
        if self.name.is_empty() {
            default_base_name(request)
        } else {
            self.name.clone()
        }
    }
}

fn prepare(opts: &Options) -> Result<Prepared> {
    let refs_all = load_refs()?;
    let refs = select_refs(&refs_all, &opts.ref_ids)?;
    let provider = resolve_provider(&opts.provider)?;
    let key = load_api_key(&provider)?;
    let prompts = load_prompt_set(opts.prompts_dir.as_deref())?;
    let modifiers = resolve_modifiers(opts)?;
    let expression = if opts.random_expression {
        pick_random_expression()
    } else {
        opts.expression.trim().to_owned()
    };
    Ok(Prepared {
        refs_all,
        refs,
        provider,
        key,
        prompts,
        effort: effort_or_default(&opts.effort),
        expression,
        modifiers,
    })
}

fn resolve_modifiers(opts: &Options) -> Result<Vec<Modifier>> {
    if opts.no_modifiers {
        return Ok(Vec::new());
    }
    let (mut min_count, mut max_count) = if opts.modifier_min == 0 && opts.modifier_max == 0 {
        (
            i64::from(crate::modifiers::DEFAULT_MOD_MIN),
            i64::from(crate::modifiers::DEFAULT_MOD_MAX),
        )
    } else {
        let min_count = if opts.modifier_min == 0 {
            opts.modifier_max
        } else {
            opts.modifier_min
        };
        let max_count = if opts.modifier_max == 0 {
            opts.modifier_min
        } else {
            opts.modifier_max
        };
        (min_count, max_count)
    };
    min_count = min_count.max(0);
    max_count = max_count.max(min_count);
    if min_count < 0 || max_count < 0 || min_count > max_count {
        bail!("invalid modifier range {min_count}-{max_count}");
    }
    let catalog = load_modifier_catalog(None)?;
    pick_random_modifiers(&catalog, min_count, max_count, &opts.request)
}

fn build_result(
    opts: &Options,
    prep: &Prepared,
    plan: &PromptPlan,
) -> Result<(ResultData, Vec<RefAsset>)> {
    let ratio = if opts.ratio.is_empty() {
        plan.aspect.clone()
    } else {
        opts.ratio.clone()
    };
    let ratio = ratio_or_default(&ratio);
    let mut final_expression = prep.expression.clone();
    if final_expression.is_empty() {
        final_expression.clone_from(&plan.expression);
    }
    if final_expression.is_empty() {
        final_expression = pick_random_expression();
    }
    let prompt = normalize_prompt_ratio(&plan.prompt, &ratio);
    let prompt = if prompt
        .to_lowercase()
        .contains(&final_expression.to_lowercase())
    {
        prompt
    } else {
        format!(
            "{} Expression: {}.",
            prompt.trim(),
            final_expression.trim_end_matches(['.', ' '])
        )
    };

    let selected = select_plan_refs(&prep.refs_all, &prep.refs, &plan.refs, &opts.request)?;

    let res = ResultData {
        request: opts.request.clone(),
        prompt,
        expression: final_expression,
        aspect_ratio: ratio,
        refs: selected.iter().map(|r| r.id.clone()).collect(),
        image_model: IMAGE_MODEL.to_owned(),
        prompt_model: CHAT_MODEL.to_owned(),
        image_path: String::new(),
        image_paths: Vec::new(),
        cost_usd: 0.0,
        dry_run: opts.dry_run,
        request_id: String::new(),
        effort: prep.effort.clone(),
        provider: prep.provider.clone(),
        modifiers: chosen_modifiers(&prep.modifiers),
        prompt_attempts: plan.attempts,
        prompt_reasoning: plan
            .reasoning
            .iter()
            .map(|trace| PromptTraceOut {
                attempt: trace.attempt,
                reasoning: trace.reasoning.clone(),
                issues: trace.issues.clone(),
            })
            .collect(),
    };

    Ok((res, selected))
}

fn select_plan_refs(
    all: &[RefAsset],
    current: &[RefAsset],
    planned: &[String],
    request: &str,
) -> Result<Vec<RefAsset>> {
    if planned.is_empty() {
        return Ok(current.to_vec());
    }
    let mut out = current.to_vec();
    let mut seen: Vec<String> = out.iter().map(|r| r.id.clone()).collect();
    for id in planned {
        if seen.iter().any(|existing| existing == id) {
            continue;
        }
        let Some(reference) = all.iter().find(|r| &r.id == id) else {
            bail!("prompt model chose unknown ref {id:?}");
        };
        seen.push(reference.id.clone());
        out.push(reference.clone());
    }
    let lower = request.to_ascii_lowercase();
    let body_requested = [
        "naked",
        "nude",
        "topless",
        "full body",
        "whole body",
        "all fours",
        "on all fours",
        "legs spread",
        "spread-legged",
        "spread legs",
        "ass",
        "rear",
        "from behind",
        "pussy",
        "tits",
        "breasts",
        "thighs",
        "cum on",
    ]
    .iter()
    .any(|term| lower.contains(term));
    let back_requested = [
        "from behind",
        "rear",
        "ass",
        "all fours",
        "back",
        "over my shoulder",
        "over shoulder",
        "glutes",
        "butt",
        "buttocks",
    ]
    .iter()
    .any(|term| lower.contains(term));
    if body_requested
        && !seen.iter().any(|id| id == "body_front")
        && let Some(reference) = all.iter().find(|r| r.id == "body_front")
    {
        seen.push(reference.id.clone());
        out.push(reference.clone());
    }
    if back_requested
        && !seen.iter().any(|id| id == "body_back")
        && let Some(reference) = all.iter().find(|r| r.id == "body_back")
    {
        seen.push(reference.id.clone());
        out.push(reference.clone());
    }
    Ok(out)
}

fn write_prompt(
    key: &str,
    request: &str,
    expression: &str,
    refs: &[RefAsset],
    prompts: &crate::prompts::PromptSet,
    effort: &str,
    modifiers: &[Modifier],
) -> Result<PromptPlan> {
    let modifier_block = render_modifier_block(modifiers);
    let mut messages = vec![
        ChatMessageOut {
            role: "system".to_owned(),
            content: render_system_prompt(prompts, refs),
        },
        ChatMessageOut {
            role: "user".to_owned(),
            content: render_user_prompt(prompts, request, expression, &modifier_block),
        },
    ];

    let mut last_err: Option<anyhow::Error> = None;
    let mut traces: Vec<PromptTrace> = Vec::new();

    for attempt in 1..=MAX_PROMPT_ATTEMPTS {
        let (plan, content, trace) = request_prompt_plan(key, &messages, effort, attempt);
        traces.push(trace);
        let Some(plan) = plan else {
            if let Some(ref err) = last_err {
                let _ = err;
            }
            continue;
        };
        let mut plan = plan;
        plan.prompt = repair_prompt(&plan.prompt);
        let issues = validate_generated_prompt(&plan.prompt);
        if issues.is_empty() {
            plan.prompt = enforce_prompt_constraints(&plan.prompt);
            plan.attempts = attempt;
            plan.reasoning = traces;
            return Ok(plan);
        }
        last_err = Some(anyhow!(
            "prompt failed validation (attempt {attempt}/{MAX_PROMPT_ATTEMPTS}): {}",
            issues.join("; ")
        ));
        if let Some(last) = traces.last_mut() {
            last.issues.clone_from(&issues);
        }
        messages.push(ChatMessageOut {
            role: "assistant".to_owned(),
            content,
        });
        messages.push(ChatMessageOut {
            role: "user".to_owned(),
            content: prompt_correction_message(&issues),
        });
    }

    Err(last_err.unwrap_or_else(|| anyhow!("prompt model failed to produce a usable prompt")))
}

fn request_prompt_plan(
    key: &str,
    messages: &[ChatMessageOut],
    effort: &str,
    attempt: u8,
) -> (Option<PromptPlan>, String, PromptTrace) {
    let mut trace = PromptTrace {
        attempt,
        reasoning: String::new(),
        issues: Vec::new(),
    };
    let request = ChatRequest {
        model: CHAT_MODEL.to_owned(),
        messages: messages
            .iter()
            .map(|m| ChatMessageOut {
                role: m.role.clone(),
                content: m.content.clone(),
            })
            .collect(),
        temperature: PROMPT_TEMPERATURE,
        max_tokens: PROMPT_MAX_TOKENS,
        reasoning_effort: Some(effort.to_owned()),
    };

    let url = format!("{}/api/v1/chat/completions", nanogpt_base());
    let response: Result<ChatResponse> = post_json(&url, key, &request, Some(PROMPT_TIMEOUT), true);
    let response = match response {
        Ok(response) => response,
        Err(err) => {
            trace.issues.push(err.to_string());
            return (None, String::new(), trace);
        }
    };
    let Some(choice) = response.choices.into_iter().next() else {
        trace
            .issues
            .push("prompt model returned no choices".to_owned());
        return (None, String::new(), trace);
    };
    trace.reasoning = message_reasoning(&choice.message);
    let content = choice.message.content;
    match parse_prompt_plan(&content) {
        Ok(plan) => (Some(plan), content, trace),
        Err(err) => {
            trace.issues.push(err.to_string());
            (None, content, trace)
        }
    }
}

fn message_reasoning(message: &ChatMessageIn) -> String {
    let reasoning = message.reasoning.trim();
    if !reasoning.is_empty() {
        return reasoning.to_owned();
    }
    message.reasoning_content.trim().to_owned()
}

fn generate_images(
    opts: &Options,
    key: &str,
    refs: &[RefAsset],
    res: &mut ResultData,
) -> Result<()> {
    let provider = provider_or_default(&opts.provider);
    let legacy = provider == PROVIDER_NANOGPT_LEGACY;
    let payload = if legacy {
        build_legacy_image_payload(opts.n, &res.prompt, &res.aspect_ratio, refs)?
    } else {
        build_normalized_image_payload(opts.n, &res.prompt, &res.aspect_ratio, refs)?
    };
    let url = if legacy {
        format!("{}/api/v1/images/generations", nanogpt_base())
    } else {
        format!("{}/api/v1/images", nanogpt_base())
    };
    let response: ImageResponse = post_json(&url, key, &payload, Some(IMAGE_TIMEOUT), false)?;
    if response.data.is_empty() {
        bail!("image API returned no images");
    }
    fs::create_dir_all(&opts.out_dir)
        .with_context(|| format!("create output dir {}", opts.out_dir))?;
    let base = opts.name_or_default(&res.request);
    let paths = save_images(&opts.out_dir, &base, &response.data)?;
    res.image_path.clone_from(&paths[0]);
    res.image_paths = paths;
    res.cost_usd = response.cost;
    res.request_id = response.request_id;
    write_sidecar(opts, &base, res)
}

fn save_images(out_dir: &str, base: &str, data: &[ImageDatum]) -> Result<Vec<String>> {
    let mut paths = Vec::with_capacity(data.len());
    for (index, item) in data.iter().enumerate() {
        let raw = BASE64
            .decode(&item.b64_json)
            .with_context(|| format!("decode image {index}"))?;
        let name = if data.len() > 1 {
            format!("{base}-{}", index + 1)
        } else {
            base.to_owned()
        };
        let path = Path::new(out_dir).join(format!("{name}{}", ext_for_bytes(&raw)));
        fs::write(&path, &raw).with_context(|| format!("write image {}", path.display()))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(FILE_MODE))
            .with_context(|| format!("secure image {}", path.display()))?;
        paths.push(path.display().to_string());
    }
    Ok(paths)
}

fn build_legacy_image_payload(
    n: u32,
    prompt: &str,
    ratio: &str,
    refs: &[RefAsset],
) -> Result<ImageRequest> {
    let mut urls = Vec::with_capacity(refs.len());
    for reference in refs {
        urls.push(data_url(reference)?);
    }
    Ok(ImageRequest {
        model: IMAGE_MODEL.to_owned(),
        prompt: prompt.to_owned(),
        resolution: ratio.to_owned(),
        aspect_ratio: String::new(),
        n_images: n,
        n: 0,
        show_explicit_content: true,
        image_data_urls: urls,
        input_references: Vec::new(),
    })
}

fn build_normalized_image_payload(
    n: u32,
    prompt: &str,
    ratio: &str,
    refs: &[RefAsset],
) -> Result<ImageRequest> {
    let mut references = Vec::with_capacity(refs.len());
    for reference in refs {
        references.push(InputReference {
            r#type: "image_url".to_owned(),
            image_url: InputImageUrl {
                url: data_url(reference)?,
            },
        });
    }
    Ok(ImageRequest {
        model: IMAGE_MODEL.to_owned(),
        prompt: prompt.to_owned(),
        resolution: ratio.to_owned(),
        aspect_ratio: String::new(),
        n_images: 0,
        n,
        show_explicit_content: true,
        image_data_urls: Vec::new(),
        input_references: references,
    })
}

static NON_ALNUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-zA-Z0-9]+").unwrap());

fn default_base_name(request: &str) -> String {
    let slug = NON_ALNUM.replace_all(request, "-").to_ascii_lowercase();
    let slug = slug.trim_matches('-');
    let mut slug = if slug.is_empty() {
        "shot".to_owned()
    } else {
        slug.to_owned()
    };
    if slug.len() > MAX_SLUG_LEN {
        slug.truncate(MAX_SLUG_LEN);
        slug = slug.trim_matches('-').to_owned();
    }
    format!("photobooth-{}-{slug}", Local::now().format("%Y%m%d-%H%M%S"))
}

fn ext_for_bytes(bytes: &[u8]) -> &'static str {
    if bytes.len() > 3
        && bytes[0] == 0x89
        && bytes[1] == b'P'
        && bytes[2] == b'N'
        && bytes[3] == b'G'
    {
        EXT_PNG
    } else if bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        EXT_JPG
    } else if bytes.len() > 11 && &bytes[8..12] == b"WEBP" {
        ".webp"
    } else {
        EXT_PNG
    }
}

fn write_sidecar(opts: &Options, base: &str, res: &ResultData) -> Result<()> {
    let mut meta = serde_json::Map::new();
    meta.insert("tool".to_owned(), serde_json::json!("photobooth"));
    meta.insert("request".to_owned(), serde_json::json!(res.request));
    meta.insert("prompt".to_owned(), serde_json::json!(res.prompt));
    meta.insert("expression".to_owned(), serde_json::json!(res.expression));
    meta.insert(
        "aspect_ratio".to_owned(),
        serde_json::json!(res.aspect_ratio),
    );
    meta.insert("refs".to_owned(), serde_json::json!(res.refs));
    meta.insert("image_model".to_owned(), serde_json::json!(res.image_model));
    meta.insert(
        "prompt_model".to_owned(),
        serde_json::json!(res.prompt_model),
    );
    meta.insert("effort".to_owned(), serde_json::json!(res.effort));
    meta.insert("provider".to_owned(), serde_json::json!(res.provider));
    meta.insert("modifiers".to_owned(), serde_json::json!(res.modifiers));
    meta.insert("image_path".to_owned(), serde_json::json!(res.image_path));
    meta.insert("image_paths".to_owned(), serde_json::json!(res.image_paths));
    meta.insert("cost_usd".to_owned(), serde_json::json!(res.cost_usd));
    meta.insert("request_id".to_owned(), serde_json::json!(res.request_id));
    meta.insert("dry_run".to_owned(), serde_json::json!(res.dry_run));
    if res.prompt_attempts > 0 {
        meta.insert(
            "prompt_attempts".to_owned(),
            serde_json::json!(res.prompt_attempts),
        );
    }
    if !res.prompt_reasoning.is_empty() {
        meta.insert(
            "prompt_reasoning".to_owned(),
            serde_json::json!(res.prompt_reasoning),
        );
    }
    write_metadata_file(
        opts.metadata_dir.as_deref(),
        base,
        &serde_json::Value::Object(meta),
    )
}

fn effort_or_default(effort: &str) -> String {
    let effort = effort.trim();
    if effort.is_empty() {
        DEFAULT_EFFORT.to_owned()
    } else {
        effort.to_owned()
    }
}

pub(crate) fn valid_effort(effort: &str) -> bool {
    matches!(effort, "low" | "high" | "max")
}

#[allow(dead_code)]
fn _keep_ratio_constants() -> [&'static str; 7] {
    [
        RATIO_SQUARE,
        RATIO_WIDE,
        RATIO_TALL,
        RATIO_LAND,
        RATIO_PORTRAIT,
        RATIO_STD,
        RATIO_VERT,
    ]
}
