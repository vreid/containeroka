//! Embedded Neroka reference images and manifest handling.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use rust_embed::RustEmbed;
use serde::Deserialize;

#[derive(RustEmbed)]
#[folder = "assets/refs"]
struct RefAssets;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RefAsset {
    pub(crate) id: String,
    pub(crate) file: String,
    pub(crate) description: String,
    #[serde(default)]
    pub(crate) default: bool,
    #[serde(default)]
    #[allow(dead_code)]
    pub(crate) tags: Vec<String>,
    #[serde(skip)]
    pub(crate) mime: String,
}

#[derive(Deserialize)]
struct RefManifest {
    refs: Vec<RefAsset>,
}

pub(crate) fn load_refs() -> Result<Vec<RefAsset>> {
    let data = RefAssets::get("manifest.json")
        .ok_or_else(|| anyhow!("read embedded manifest: missing"))?;
    let mut manifest: RefManifest =
        serde_json::from_slice(&data.data).context("parse embedded manifest")?;

    if manifest.refs.is_empty() {
        bail!("embedded manifest has no refs");
    }

    let mut seen = HashSet::new();
    for reference in &mut manifest.refs {
        validate_ref(reference, &mut seen)?;
    }

    Ok(manifest.refs)
}

fn validate_ref(reference: &mut RefAsset, seen: &mut HashSet<String>) -> Result<()> {
    reference.id = reference.id.trim().to_owned();
    if reference.id.is_empty() {
        bail!("manifest ref has empty id");
    }
    if !seen.insert(reference.id.clone()) {
        bail!("manifest has duplicate ref id {:?}", reference.id);
    }
    if reference.file.is_empty()
        || Path::new(&reference.file)
            .file_name()
            .and_then(|name| name.to_str())
            != Some(reference.file.as_str())
    {
        bail!(
            "manifest ref {:?} has invalid file {:?}",
            reference.id,
            reference.file
        );
    }
    if RefAssets::get(&reference.file).is_none() {
        bail!(
            "ref {:?} file {:?} missing from embed",
            reference.id,
            reference.file
        );
    }

    let Some(mime) = mime_for_file(&reference.file) else {
        bail!("ref {:?} has unsupported image extension", reference.id);
    };
    reference.mime = mime.to_owned();

    Ok(())
}

fn mime_for_file(file: &str) -> Option<&'static str> {
    let ext = Path::new(file)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)?;
    match ext.as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

pub(crate) fn select_refs(all: &[RefAsset], explicit: &str) -> Result<Vec<RefAsset>> {
    let by_id: HashMap<&str, &RefAsset> = all.iter().map(|r| (r.id.as_str(), r)).collect();
    if explicit.trim().is_empty() {
        return default_refs(all);
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in explicit.split(',') {
        let id = part.trim();
        if id.is_empty() || !seen.insert(id.to_owned()) {
            continue;
        }
        let Some(reference) = by_id.get(id) else {
            bail!("unknown ref {:?} (available: {})", id, ref_ids(all));
        };
        out.push((*reference).clone());
    }

    if out.is_empty() {
        bail!("--ref was empty");
    }

    Ok(out)
}

fn default_refs(all: &[RefAsset]) -> Result<Vec<RefAsset>> {
    let out: Vec<RefAsset> = all.iter().filter(|r| r.default).cloned().collect();
    if out.is_empty() {
        bail!("no default ref in manifest; pass --ref");
    }
    Ok(out)
}

fn ref_ids(all: &[RefAsset]) -> String {
    let ids: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
    ids.join(", ")
}

pub(crate) fn data_url(reference: &RefAsset) -> Result<String> {
    let data = RefAssets::get(&reference.file)
        .ok_or_else(|| anyhow!("read ref {:?}: missing from embed", reference.id))?;
    Ok(format!(
        "data:{};base64,{}",
        reference.mime,
        BASE64.encode(data.data)
    ))
}
