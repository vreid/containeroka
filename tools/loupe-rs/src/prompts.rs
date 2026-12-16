use std::collections::HashMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rust_embed::RustEmbed;

const PROMPT_PLACEHOLDER_IMAGES: &str = "{{IMAGES}}";
const PROMPT_PLACEHOLDER_QUESTION: &str = "{{QUESTION}}";
const PROMPTS_DIR_ENV: &str = "LOUPE_PROMPTS_DIR";

#[derive(RustEmbed)]
#[folder = "assets/prompts"]
struct PromptAssets;

struct PromptFragment {
    body: String,
}

pub(crate) struct PromptSet {
    system: Vec<PromptFragment>,
    user: Vec<PromptFragment>,
}

pub(crate) fn load_prompt_set(dir: Option<&str>) -> Result<PromptSet> {
    let override_dir = dir
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            env::var(PROMPTS_DIR_ENV)
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        });

    if let Some(root) = override_dir {
        return load_prompt_set_from_dir(Path::new(&root));
    }

    let system = load_embedded_dir("system")?;
    let user = load_embedded_dir("user")?;
    finish_set(system, user, "assets/prompts")
}

fn finish_set(
    system: Vec<PromptFragment>,
    user: Vec<PromptFragment>,
    root: &str,
) -> Result<PromptSet> {
    if system.is_empty() {
        bail!("no system prompts found in {root}/system");
    }
    if user.is_empty() {
        bail!("no user prompts found in {root}/user");
    }

    Ok(PromptSet { system, user })
}

fn load_embedded_dir(dir: &str) -> Result<Vec<PromptFragment>> {
    let prefix = format!("{dir}/");
    let mut names: Vec<String> = PromptAssets::iter()
        .map(std::borrow::Cow::into_owned)
        .filter(|path| path.starts_with(&prefix) && path.to_ascii_lowercase().ends_with(".md"))
        .collect();
    names.sort();

    let mut parts = Vec::with_capacity(names.len());
    for name in names {
        let data = PromptAssets::get(&name)
            .ok_or_else(|| anyhow::anyhow!("read prompt {name}: missing from embed"))?;
        let body = String::from_utf8(data.data.into_owned())
            .with_context(|| format!("read prompt {name}: invalid UTF-8"))?;
        let body = body.trim().to_owned();
        if !body.is_empty() {
            parts.push(PromptFragment { body });
        }
    }

    Ok(parts)
}

fn load_prompt_set_from_dir(root: &Path) -> Result<PromptSet> {
    let system = load_fs_dir(&root.join("system"))?;
    let user = load_fs_dir(&root.join("user"))?;
    finish_set(system, user, &root.display().to_string())
}

fn load_fs_dir(dir: &Path) -> Result<Vec<PromptFragment>> {
    let mut names: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("read prompt dir {}", dir.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    names.sort();

    let mut parts = Vec::with_capacity(names.len());
    for path in names {
        let body =
            fs::read_to_string(&path).with_context(|| format!("read prompt {}", path.display()))?;
        let body = body.trim().to_owned();
        if !body.is_empty() {
            parts.push(PromptFragment { body });
        }
    }

    Ok(parts)
}

fn render_fragments(parts: &[PromptFragment], vars: &HashMap<&str, String>) -> String {
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let mut rendered = part.body.clone();
        for (key, value) in vars {
            rendered = rendered.replace(key, value);
        }
        let rendered = rendered.trim().to_owned();
        if !rendered.is_empty() {
            out.push(rendered);
        }
    }

    format!("{}\n", out.join("\n\n"))
}

pub(crate) fn render_system_prompt(set: &PromptSet) -> String {
    render_fragments(&set.system, &HashMap::new())
}

pub(crate) fn render_user_prompt(set: &PromptSet, images: &[String], question: &str) -> String {
    let mut image_lines = String::new();
    for (index, image) in images.iter().enumerate() {
        let _ = writeln!(image_lines, "Image {}: {image}", index + 1);
    }

    let question = question.trim();
    let question = if question.is_empty() {
        "No specific question — give a full description."
    } else {
        question
    };

    let vars = HashMap::from([
        (
            PROMPT_PLACEHOLDER_IMAGES,
            image_lines.trim_end_matches('\n').to_owned(),
        ),
        (PROMPT_PLACEHOLDER_QUESTION, question.to_owned()),
    ]);

    render_fragments(&set.user, &vars)
}
