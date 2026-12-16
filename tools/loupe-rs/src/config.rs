use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};

pub(crate) const DEFAULT_MODEL: &str = "yetalabs/kimi-k3.1-pro-abliterated";
pub(crate) const DEFAULT_EFFORT: &str = "max";
pub(crate) const DEFAULT_TOKENS: u32 = 2048;
pub(crate) const TOKEN_MIN: u32 = 1;
pub(crate) const TOKEN_MAX: u32 = 32_768;
pub(crate) const PROMPT_TIMEOUT: Duration = Duration::from_secs(240);
pub(crate) const NANO_GPT_BASE_URL: &str = "https://api.nano-gpt.com";
pub(crate) const ERR_BODY_LIMIT: usize = 2000;

pub(crate) fn api_base() -> String {
    match env::var("NANO_GPT_BASE_URL") {
        Ok(value) if !value.trim().is_empty() => value.trim().trim_end_matches('/').to_owned(),
        _ => NANO_GPT_BASE_URL.to_owned(),
    }
}

pub(crate) fn load_api_key() -> Result<String> {
    load_key("NANO_GPT_API_KEY", &["NANO_GPT_API_KEY", "NANOGPT_API_KEY"])
}

fn load_key(label: &str, names: &[&str]) -> Result<String> {
    for name in names {
        if let Ok(value) = env::var(name) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Ok(trimmed.to_owned());
            }
        }
    }

    let home = env::home_dir().ok_or_else(|| anyhow!("{label} not set: cannot locate home dir"))?;
    read_env_key(&home.join(".env"), names, label)
}

fn read_env_key(path: &PathBuf, names: &[&str], label: &str) -> Result<String> {
    let file = File::open(path)
        .with_context(|| format!("{label} not set and cannot read {}", path.display()))?;
    let reader = BufReader::new(file);

    for line in reader.lines() {
        let line = line.with_context(|| format!("read {}", path.display()))?;
        if let Some(value) = match_env_line(&line, names) {
            return Ok(value);
        }
    }

    bail!("{label} not found in environment or {}", path.display())
}

fn match_env_line(line: &str, names: &[&str]) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }

    let line = line.strip_prefix("export ").unwrap_or(line);
    let (key, value) = line.split_once('=')?;
    let key = key.trim();

    if !names.contains(&key) {
        return None;
    }

    let value = value.trim();
    let unquoted = strip_quotes(value);
    Some(unquoted.to_owned())
}

fn strip_quotes(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2
        && ((bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\''))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

pub(crate) fn truncate(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }

    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }

    format!("{}…", &text[..end])
}
