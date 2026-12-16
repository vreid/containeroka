use std::fs;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::Local;
use reqwest::blocking::Client;
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};

use crate::config::{ERR_BODY_LIMIT, PROMPT_TIMEOUT, api_base, load_api_key, truncate};
use crate::metadata::write_metadata_file;
use crate::prompts::{load_prompt_set, render_system_prompt, render_user_prompt};

const JSON_INDENT: &str = "  ";
const TEMPERATURE: f64 = 0.7;

const MIME_JPEG: &str = "image/jpeg";
const MIME_PNG: &str = "image/png";
const MIME_WEBP: &str = "image/webp";
const MIME_GIF: &str = "image/gif";

#[derive(Debug, Clone)]
pub(crate) struct Options {
    pub question: String,
    pub images: Vec<String>,
    pub effort: String,
    pub model: String,
    pub max_tokens: u32,
    pub prompts_dir: Option<String>,
    pub metadata_dir: Option<String>,
    pub dry_run: bool,
    pub json_output: bool,
}

#[derive(Serialize, Deserialize)]
struct ContentPart {
    #[serde(rename = "type")]
    kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_url: Option<ImageUrlPart>,
}

#[derive(Serialize, Deserialize)]
struct ImageUrlPart {
    url: String,
}

#[derive(Serialize)]
struct ChatMessage {
    role: String,
    content: Vec<ContentPart>,
}

#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f64,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<String>,
}

#[derive(Deserialize)]
struct ChatResponse {
    #[allow(dead_code)]
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    usage: Usage,
}

#[derive(Deserialize)]
struct Choice {
    message: ResponseMessage,
}

#[derive(Deserialize)]
struct ResponseMessage {
    #[serde(default)]
    content: String,
}

#[derive(Deserialize, Default)]
struct Usage {
    #[serde(default)]
    prompt_tokens: u32,
    #[serde(default)]
    total_tokens: u32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ResultData {
    pub images: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub question: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answer: String,
    pub model: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub effort: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub system_prompt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub user_prompt: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub total_tokens: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub prompt_tokens: u32,
    #[serde(skip_serializing_if = "is_false")]
    pub dry_run: bool,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct Metadata {
    tool: &'static str,
    images: Vec<String>,
    question: String,
    answer: String,
    model: String,
    effort: String,
    system_prompt: String,
    user_prompt: String,
    total_tokens: u32,
    prompt_tokens: u32,
    dry_run: bool,
}

pub(crate) fn execute(opts: &Options) -> Result<ResultData> {
    let prompts = load_prompt_set(opts.prompts_dir.as_deref())?;
    let system_prompt = render_system_prompt(&prompts);
    let user_prompt = render_user_prompt(&prompts, &opts.images, &opts.question);

    let mut result = ResultData {
        images: opts.images.clone(),
        question: opts.question.trim().to_owned(),
        answer: String::new(),
        model: opts.model.clone(),
        effort: opts.effort.clone(),
        system_prompt,
        user_prompt,
        total_tokens: 0,
        prompt_tokens: 0,
        dry_run: opts.dry_run,
    };

    if opts.dry_run {
        write_metadata(opts, &result)?;
        return Ok(result);
    }

    let key = load_api_key()?;
    let parts = build_content_parts(&result.user_prompt, &opts.images)?;

    let request = ChatRequest {
        model: opts.model.clone(),
        messages: vec![
            ChatMessage {
                role: "system".to_owned(),
                content: vec![ContentPart {
                    kind: "text".to_owned(),
                    text: Some(result.system_prompt.clone()),
                    image_url: None,
                }],
            },
            ChatMessage {
                role: "user".to_owned(),
                content: parts,
            },
        ],
        temperature: TEMPERATURE,
        max_tokens: opts.max_tokens,
        reasoning_effort: Some(opts.effort.clone()),
    };

    let response: ChatResponse = post_json(
        &format!("{}/api/v1/chat/completions", api_base()),
        &key,
        &request,
        PROMPT_TIMEOUT,
    )?;

    let choice = response
        .choices
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("model returned no choices"))?;

    choice.message.content.trim().clone_into(&mut result.answer);
    result.total_tokens = response.usage.total_tokens;
    result.prompt_tokens = response.usage.prompt_tokens;

    write_metadata(opts, &result)?;
    Ok(result)
}

fn write_metadata(opts: &Options, res: &ResultData) -> Result<()> {
    let meta = Metadata {
        tool: "loupe",
        images: res.images.clone(),
        question: res.question.clone(),
        answer: res.answer.clone(),
        model: res.model.clone(),
        effort: res.effort.clone(),
        system_prompt: res.system_prompt.clone(),
        user_prompt: res.user_prompt.clone(),
        total_tokens: res.total_tokens,
        prompt_tokens: res.prompt_tokens,
        dry_run: res.dry_run,
    };
    let name = format!("loupe-{}", Local::now().format("%Y%m%d-%H%M%S"));
    write_metadata_file(opts.metadata_dir.as_deref(), &name, &meta)
}

fn build_content_parts(user_prompt: &str, images: &[String]) -> Result<Vec<ContentPart>> {
    let mut parts = Vec::with_capacity(images.len() + 1);
    parts.push(ContentPart {
        kind: "text".to_owned(),
        text: Some(user_prompt.to_owned()),
        image_url: None,
    });

    for (index, image) in images.iter().enumerate() {
        let data_url = image_data_url(image).with_context(|| format!("image {}", index + 1))?;
        parts.push(ContentPart {
            kind: "image_url".to_owned(),
            text: None,
            image_url: Some(ImageUrlPart { url: data_url }),
        });
    }

    Ok(parts)
}

fn image_data_url(path: &str) -> Result<String> {
    let data = fs::read(path).with_context(|| format!("read {path}"))?;
    if data.is_empty() {
        bail!("empty image");
    }

    let mime = detect_image_mime(&data);
    match mime {
        Some(mime) => Ok(format!("data:{mime};base64,{}", BASE64.encode(&data))),
        None => bail!("unsupported image type (use jpeg/png/webp/gif)"),
    }
}

fn detect_image_mime(data: &[u8]) -> Option<&'static str> {
    if data.len() >= 3 && data[..3] == [0xFF, 0xD8, 0xFF] {
        return Some(MIME_JPEG);
    }
    if data.len() >= 8 && data[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(MIME_PNG);
    }
    if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Some(MIME_WEBP);
    }
    if data.len() >= 6 && (&data[..6] == b"GIF87a" || &data[..6] == b"GIF89a") {
        return Some(MIME_GIF);
    }

    None
}

fn post_json<T: Serialize, R: for<'de> Deserialize<'de>>(
    url: &str,
    api_key: &str,
    payload: &T,
    timeout: Duration,
) -> Result<R> {
    let body = serde_json::to_vec(payload).context("encode request")?;
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(
        AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {api_key}")).context("build auth header")?,
    );

    let client = Client::builder()
        .timeout(timeout)
        .build()
        .context("build http client")?;
    let response = client
        .post(url)
        .headers(headers)
        .body(body)
        .send()
        .with_context(|| format!("request {url}"))?;

    let status = response.status();
    let raw = response.text().context("read response")?;
    if !status.is_success() {
        bail!(
            "HTTP {} from {url}: {}",
            status.as_u16(),
            truncate(&raw, ERR_BODY_LIMIT)
        );
    }

    serde_json::from_str(&raw).map_err(|err| anyhow!("decode response: {err}"))
}

pub(crate) fn json_indent() -> &'static str {
    JSON_INDENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_image_signatures() {
        assert_eq!(
            detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(MIME_JPEG)
        );
        assert_eq!(
            detect_image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some(MIME_PNG)
        );
        assert_eq!(detect_image_mime(b"RIFF0000WEBP"), Some(MIME_WEBP));
        assert_eq!(detect_image_mime(b"GIF89a"), Some(MIME_GIF));
        assert_eq!(detect_image_mime(b"not an image"), None);
    }
}
