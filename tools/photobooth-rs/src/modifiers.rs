//! Random modifier catalog with request and cross-modifier conflict filtering.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rust_embed::RustEmbed;
use serde::Serialize;

pub(crate) const DEFAULT_MOD_MIN: u8 = 2;
pub(crate) const DEFAULT_MOD_MAX: u8 = 4;
const MODIFIERS_DIR_ENV: &str = "PHOTOBOOTH_MODIFIERS_DIR";

#[derive(RustEmbed)]
#[folder = "assets/modifiers"]
struct ModifierAssets;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ModifierChosen {
    pub(crate) category: String,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) body: String,
}

#[derive(Debug, Clone)]
pub(crate) struct Modifier {
    pub(crate) category: String,
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) body: String,
}

impl Modifier {
    fn chosen(&self) -> ModifierChosen {
        ModifierChosen {
            category: self.category.clone(),
            id: self.id.clone(),
            name: self.name.clone(),
            body: self.body.clone(),
        }
    }
}

type Catalog = HashMap<String, Vec<Modifier>>;

pub(crate) fn load_modifier_catalog(dir: Option<&str>) -> Result<Catalog> {
    let override_dir = dir
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            std::env::var(MODIFIERS_DIR_ENV)
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        });

    if let Some(root) = override_dir {
        return load_catalog_from_dir(Path::new(&root));
    }

    load_embedded_catalog()
}

fn load_embedded_catalog() -> Result<Catalog> {
    let mut categories: Vec<String> = ModifierAssets::iter()
        .map(std::borrow::Cow::into_owned)
        .filter_map(|path| {
            path.split_once('/')
                .map(|(category, _)| category.to_owned())
        })
        .collect();
    categories.sort();
    categories.dedup();

    let mut catalog = Catalog::new();
    for category in categories {
        let prefix = format!("{category}/");
        let mut names: Vec<String> = ModifierAssets::iter()
            .map(std::borrow::Cow::into_owned)
            .filter(|path| path.starts_with(&prefix) && path.to_ascii_lowercase().ends_with(".md"))
            .collect();
        names.sort();

        let mut items = Vec::with_capacity(names.len());
        for name in names {
            let data = ModifierAssets::get(&name)
                .ok_or_else(|| anyhow::anyhow!("read modifier {name}: missing from embed"))?;
            let body = String::from_utf8(data.data.into_owned())
                .with_context(|| format!("read modifier {name}: invalid UTF-8"))?;
            let body = body.trim().to_owned();
            if body.is_empty() {
                continue;
            }
            let stem = name
                .rsplit_once('/')
                .map_or(name.as_str(), |(_, file)| file)
                .trim_end_matches(".md")
                .to_owned();
            items.push(Modifier {
                category: category.clone(),
                id: stem.clone(),
                name: stem,
                body,
            });
        }
        if !items.is_empty() {
            catalog.insert(category, items);
        }
    }

    if catalog.is_empty() {
        bail!("no modifiers found in embedded assets");
    }
    Ok(catalog)
}

fn load_catalog_from_dir(root: &Path) -> Result<Catalog> {
    let mut catalog = Catalog::new();
    for entry in
        fs::read_dir(root).with_context(|| format!("read modifiers dir {}", root.display()))?
    {
        let entry = entry.with_context(|| format!("read modifiers dir {}", root.display()))?;
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let category = entry.file_name().to_string_lossy().into_owned();
        let mut names: Vec<PathBuf> = fs::read_dir(entry.path())
            .with_context(|| format!("read modifier category {}", entry.path().display()))?
            .filter_map(Result::ok)
            .map(|item| item.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "md"))
            .collect();
        names.sort();

        let mut items = Vec::with_capacity(names.len());
        for path in names {
            let body = fs::read_to_string(&path)
                .with_context(|| format!("read modifier {}", path.display()))?;
            let body = body.trim().to_owned();
            if body.is_empty() {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
                .to_owned();
            items.push(Modifier {
                category: category.clone(),
                id: stem.clone(),
                name: stem,
                body,
            });
        }
        if !items.is_empty() {
            catalog.insert(category, items);
        }
    }

    if catalog.is_empty() {
        bail!("no modifiers found in {}", root.display());
    }
    Ok(catalog)
}

struct Ctx {
    request: String,
}

impl Ctx {
    fn new(request: &str) -> Self {
        Self {
            request: request.trim().to_ascii_lowercase(),
        }
    }

    fn contains_any(&self, terms: &[&str]) -> bool {
        terms.iter().any(|term| self.request.contains(term))
    }
}

pub(crate) fn pick_random_modifiers(
    catalog: &Catalog,
    min_count: i64,
    max_count: i64,
    request: &str,
) -> Result<Vec<Modifier>> {
    let ctx = Ctx::new(request);
    let eligible = filter_catalog(catalog, &ctx);

    let mut categories: Vec<&String> = eligible.keys().collect();
    categories.sort();
    if categories.is_empty() {
        bail!("no compatible modifiers available");
    }

    let count = pick_count(min_count, max_count, categories.len());
    let order = sample(&categories, categories.len());
    let mut chosen = Vec::with_capacity(count);
    for category in order {
        if chosen.len() >= count {
            break;
        }
        if let Some(item) = choose(&eligible[category], &chosen) {
            chosen.push(item);
        }
    }
    Ok(chosen)
}

fn filter_catalog(catalog: &Catalog, ctx: &Ctx) -> Catalog {
    let mut out = Catalog::new();
    for (category, items) in catalog {
        let filtered: Vec<Modifier> = items
            .iter()
            .filter(|item| !conflicts_with_request(item, ctx))
            .cloned()
            .collect();
        if !filtered.is_empty() {
            out.insert(category.clone(), filtered);
        }
    }
    out
}

fn choose(candidates: &[Modifier], chosen: &[Modifier]) -> Option<Modifier> {
    let compatible: Vec<&Modifier> = candidates
        .iter()
        .filter(|item| !chosen.iter().any(|other| modifiers_conflict(item, other)))
        .collect();
    if compatible.is_empty() {
        return None;
    }
    let idx = usize::try_from(fastrand::u64(0..compatible.len() as u64)).unwrap_or(0);
    Some(compatible[idx].clone())
}

fn pick_count(min_count: i64, max_count: i64, available: usize) -> usize {
    let mut min = min_count.max(0);
    let mut max = max_count.max(min);
    let available_i = i64::try_from(available).unwrap_or(i64::MAX);
    min = min.min(available_i);
    max = max.min(available_i);
    if max == min {
        return usize::try_from(min).unwrap_or(0);
    }
    let span = u64::try_from(max - min + 1).unwrap_or(0);
    let offset = if span <= 1 { 0 } else { fastrand::u64(0..span) };
    usize::try_from(min + i64::try_from(offset).unwrap_or(0)).unwrap_or(0)
}

fn sample<'a>(items: &[&'a String], count: usize) -> Vec<&'a String> {
    let mut pool = items.to_vec();
    let mut out = Vec::with_capacity(count);
    while out.len() < count && !pool.is_empty() {
        let idx = if pool.len() <= 1 {
            0
        } else {
            usize::try_from(fastrand::u64(0..pool.len() as u64)).unwrap_or(0)
        };
        out.push(pool.swap_remove(idx));
    }
    out
}

fn modifier_key(item: &Modifier) -> String {
    format!("{}/{}", item.category, item.id)
}

fn conflicts_with_request(item: &Modifier, ctx: &Ctx) -> bool {
    let key = modifier_key(item);
    const CAM_LOW: &str = "camera/002_low_angle";
    const CAM_OVER: &str = "camera/003_overhead";
    const CAM_3Q: &str = "camera/004_three_quarter";
    const CAM_FULL: &str = "camera/005_full_body";
    const FLASH_GRADE: &str = "grade/003_flash";
    const NIGHT: &str = "grade/007_night_mode";
    const GOLDEN: &str = "lighting/001_golden_hour";
    const FLUOR: &str = "lighting/002_fluorescent_store";
    const BEDSIDE: &str = "lighting/003_bedside_lamp";
    const BLUEHOUR: &str = "lighting/004_blue_hour";
    const OVERCAST: &str = "lighting/005_overcast";
    const NEON: &str = "lighting/006_neon_blinds";
    const CANDLE: &str = "lighting/007_candlelight";
    const FLASHLIGHT: &str = "lighting/008_flash";
    const PLAYFUL: &str = "mood/003_playful";
    const JEALOUS: &str = "mood/009_jealous";
    const WORK: &str = "mood/010_work_mode";
    const NAKED_BED: &str = "nsfw/005_naked_bed";
    const CHEST: &str = "nsfw/029_chest_tease";
    const SOAKED: &str = "nsfw/017_soaked_clothes";
    const UNDRESS: &str = "nsfw/018_undressing";
    const UNDERWEAR_MOUTH: &str = "nsfw/030_underwear_mouth";
    const RAIN: &str = "weather/001_rain_window";
    const HUMID: &str = "weather/002_humid_summer";
    const SNOW: &str = "weather/003_first_snow";
    const BLOSSOM: &str = "weather/004_cherry_blossom";
    const AUTUMN: &str = "weather/005_autumn";
    const MIDDAY: &str = "weather/006_midday_heat";
    const WIND: &str = "weather/007_wind";
    const CUM_FACIAL: &str = "nsfw/001_cum_facial";
    const CUM_BODY: &str = "nsfw/002_cum_body";
    const CUM_SWALLOW: &str = "nsfw/003_cum_swallow";
    const CUM_HAIR: &str = "nsfw/028_cum_hair";

    const FLASH_TERMS: &[&str] = &[
        "bedside lamp",
        "warm lamp",
        "warm light",
        "vanity",
        "candle",
        "golden hour",
        "window light",
        "overcast",
        "daylight",
        "sunlight",
    ];
    const NIGHT_TERMS: &[&str] = &[
        "daylight",
        "sunlight",
        "sunny",
        "morning",
        "noon",
        "overcast",
        "window light",
        "golden hour",
        "beach",
        "outdoor",
        "afternoon",
        "flash",
    ];
    const BEDSIDE_TERMS: &[&str] = &[
        "beach",
        "outdoor",
        "street",
        "park",
        "garden",
        "forest",
        "daylight",
        "sunlight",
        "sunny",
        "morning",
        "noon",
        "afternoon",
        "golden hour",
        "window light",
        "bathroom",
        "bath",
        "shower",
        "kitchen",
    ];
    const NO_CUM_TERMS: &[&str] = &[
        "clean skin",
        "clean face",
        "otherwise clean",
        "no cum",
        "without cum",
        "no semen",
        "without semen",
        "no other fluid",
        "spit",
        "saliva",
        "drool",
        "chocolate",
        "period",
        "menstrual",
        "blood",
        "shit",
        "feces",
        "fecal",
        "brown streak",
        "stained brown",
    ];

    let terms: &[&str] = match key.as_str() {
        k if k == CAM_LOW => &[
            "sitting",
            "against pillows",
            "propped",
            "kneeling",
            "on my knees",
            "lying",
        ],
        k if k == CAM_OVER => &[
            "sitting",
            "kneeling",
            "standing",
            "against pillows",
            "propped",
            "on my knees",
            "upright",
            "squatting",
        ],
        k if k == CAM_3Q => &[
            "full body",
            "whole body",
            "head to toe",
            "feet",
            "walking",
            "kneeling",
            "on my knees",
            "lying",
            "sitting",
        ],
        k if k == CAM_FULL => &[
            "close-up",
            "closeup",
            "portrait",
            "headshot",
            "waist-up",
            "face only",
        ],
        k if k == FLASH_GRADE || k == FLASHLIGHT => FLASH_TERMS,
        k if k == NIGHT => NIGHT_TERMS,
        k if k == FLUOR => &[
            "bed",
            "bedroom",
            "bathroom",
            "bath",
            "shower",
            "home",
            "apartment",
            "hotel",
            "kitchen",
            "living room",
            "cozy",
            "intimate",
            "candle",
            "vanity",
            "lamp",
        ],
        k if k == GOLDEN => &[
            "night",
            "bedside",
            "lamp",
            "candle",
            "dark",
            "dim",
            "fluorescent",
            "store",
            "overcast",
            "rain",
        ],
        k if k == BEDSIDE => BEDSIDE_TERMS,
        k if k == OVERCAST => &[
            "night", "bedside", "lamp", "dim", "dark", "candle", "vanity", "evening", "moon",
            "sleep",
        ],
        k if k == BLUEHOUR => &["noon", "midday", "morning", "daylight", "sunlight", "sunny"],
        k if k == NEON => &[
            "outdoor", "beach", "street", "park", "forest", "garden", "daylight", "sunlight",
            "sunny", "noon",
        ],
        k if k == CANDLE => &[
            "beach",
            "outdoor",
            "street",
            "park",
            "daylight",
            "sunlight",
            "sunny",
            "morning",
            "noon",
            "afternoon",
            "fluorescent",
            "store",
            "office",
            "overcast",
        ],
        k if k == PLAYFUL => &[
            "sad",
            "crying",
            "angry",
            "serious",
            "solemn",
            "jealous",
            "melancholy",
        ],
        k if k == JEALOUS => &[
            "happy", "smiling", "smile", "laughing", "playful", "giggling", "grinning",
        ],
        k if k == WORK => &[
            "bed", "bedroom", "bathroom", "bath", "shower", "beach", "outdoor", "hoodie",
            "sweater", "towel", "naked", "nude", "topless", "pillows", "sleep", "napping",
            "selfie",
        ],
        k if k == NAKED_BED => &[
            "shower", "bath", "bathroom", "mirror", "beach", "outdoor", "street", "kitchen",
            "sofa", "couch", "chair", "office", "car",
        ],
        k if k == SOAKED => &[
            "naked", "nude", "topless", "hoodie", "sweater", "towel", "shower", "bath", "robe",
            "dry",
        ],
        k if k == UNDRESS => &[
            "naked", "nude", "topless", "towel", "shower", "bath", "dress", "hoodie", "sweater",
        ],
        k if k == CHEST => &[
            "hoodie", "sweater", "tank top", "shirt", "dress", "towel", "shower", "bath", "mirror",
            "naked", "nude", "topless",
        ],
        k if k == UNDERWEAR_MOUTH => &["towel", "shower", "bath"],
        k if k == HUMID => &[
            "winter", "snow", "cold", "freezing", "frost", "hoodie", "sweater", "knit", "coat",
            "jacket",
        ],
        k if k == SNOW => &[
            "beach",
            "summer",
            "humid",
            "heat",
            "hot",
            "pool",
            "sea",
            "tropical",
            "sweat",
            "sunny",
            "sunlight",
            "bikini",
            "swim",
            "warm lamp",
            "bedside lamp",
            "lamp",
            "candle",
            "cozy",
            "indoor",
            "bedroom",
            "bed",
            "bathroom",
            "bath",
            "shower",
            "kitchen",
            "home",
            "apartment",
            "hotel",
            "nightstand",
            "vanity",
            "mirror",
            "pillows",
            "duvet",
            "sheets",
            "desk",
            "floor",
            "sofa",
            "couch",
            "chair",
            "room",
        ],
        k if k == MIDDAY => &[
            "night", "bedside", "lamp", "dim", "dark", "candle", "evening", "winter", "snow",
            "cold", "freezing", "frost", "indoor", "bedroom", "bathroom", "shower", "bed",
        ],
        k if k == RAIN => &[
            "beach",
            "sunny",
            "sunlight",
            "sunbathing",
            "outdoor",
            "indoor",
            "bedroom",
            "bed",
            "bathroom",
            "bath",
            "shower",
            "kitchen",
            "home",
            "apartment",
            "hotel",
            "nightstand",
            "vanity",
            "mirror",
            "pillows",
            "duvet",
            "sheets",
            "desk",
            "floor",
            "sofa",
            "couch",
            "chair",
            "room",
        ],
        k if k == AUTUMN => &[
            "summer",
            "beach",
            "snow",
            "winter",
            "spring",
            "cherry blossom",
            "pool",
            "sea",
            "tropical",
            "sweat",
            "indoor",
            "bedroom",
            "bathroom",
            "shower",
            "bed",
        ],
        k if k == BLOSSOM => &[
            "winter",
            "snow",
            "autumn",
            "fall",
            "halloween",
            "christmas",
            "indoor",
            "bedroom",
            "bathroom",
            "shower",
            "bed",
        ],
        k if k == CUM_FACIAL || k == CUM_BODY || k == CUM_SWALLOW || k == CUM_HAIR => NO_CUM_TERMS,
        k if k == WIND => &[
            "indoor", "bedroom", "bathroom", "shower", "bed", "still", "calm",
        ],
        _ => {
            if let Some(terms) = request_terms_for_key(&key) {
                return ctx.contains_any(terms);
            }
            if let Some(terms) = request_terms_for_category(item.category.as_str()) {
                return ctx.contains_any(terms);
            }
            return false;
        }
    };

    ctx.contains_any(terms)
}

fn request_terms_for_key(key: &str) -> Option<&'static [&'static str]> {
    if key == "wardrobe" {
        return Some(&[
            "hoodie",
            "sweater",
            "towel",
            "naked",
            "nude",
            "topless",
            "shirt",
            "dress",
            "bikini",
            "lingerie",
            "underwear",
            "panties",
            "bra",
            "shorts",
            "skirt",
            "jeans",
            "robe",
            "shower",
            "knit",
            "linen",
            "denim",
            "tank top",
            "t-shirt",
            "tee",
            "uniform",
        ]);
    }
    None
}

fn request_terms_for_category(category: &str) -> Option<&'static [&'static str]> {
    match category {
        "wardrobe" => Some(&[
            "hoodie",
            "sweater",
            "towel",
            "naked",
            "nude",
            "topless",
            "shirt",
            "dress",
            "bikini",
            "lingerie",
            "underwear",
            "panties",
            "bra",
            "shorts",
            "skirt",
            "jeans",
            "robe",
            "shower",
            "knit",
            "linen",
            "denim",
            "tank top",
            "t-shirt",
            "tee",
            "uniform",
        ]),
        _ => None,
    }
}

fn modifiers_conflict(a: &Modifier, b: &Modifier) -> bool {
    a.category == b.category || pair_conflict(a, b) || pair_conflict(b, a)
}

fn pair_conflict(a: &Modifier, b: &Modifier) -> bool {
    let a_key = modifier_key(a);
    let b_key = modifier_key(b);

    const FLASH_GRADE: &str = "grade/003_flash";
    const NIGHT: &str = "grade/007_night_mode";
    const FLASH_LIGHT: &str = "lighting/008_flash";
    const GOLDEN: &str = "lighting/001_golden_hour";
    const BEDSIDE: &str = "lighting/003_bedside_lamp";
    const OVERCAST: &str = "lighting/005_overcast";
    const FLUOR: &str = "lighting/002_fluorescent_store";
    const NEON: &str = "lighting/006_neon_blinds";
    const MIDDAY: &str = "weather/006_midday_heat";

    let conflicts: &[&str] = match a_key.as_str() {
        k if k == FLASH_GRADE => &[
            GOLDEN,
            BEDSIDE,
            OVERCAST,
            FLASH_LIGHT,
            "lighting/007_candlelight",
            FLUOR,
        ],
        k if k == NIGHT => &[GOLDEN, OVERCAST, FLASH_LIGHT, FLUOR],
        k if k == FLASH_LIGHT => &[
            GOLDEN,
            BEDSIDE,
            OVERCAST,
            "lighting/007_candlelight",
            FLASH_GRADE,
            FLUOR,
        ],
        k if k == GOLDEN => &[MIDDAY, NEON],
        k if k == OVERCAST => &[MIDDAY],
        k if k == NEON => &[MIDDAY],
        _ => &[],
    };
    if conflicts.contains(&b_key.as_str()) {
        return true;
    }

    wardrobe_conflicts_nsfw(&a_key, &b_key) || wardrobe_conflicts_nsfw(&b_key, &a_key)
}

fn wardrobe_conflicts_nsfw(a_key: &str, b_key: &str) -> bool {
    if !b_key.starts_with("wardrobe/") {
        return false;
    }
    matches!(
        a_key,
        "nsfw/005_naked_bed"
            | "nsfw/006_topless"
            | "nsfw/029_chest_tease"
            | "nsfw/015_mirror_nude"
            | "nsfw/016_shower_nude"
            | "nsfw/017_soaked_clothes"
            | "nsfw/018_undressing"
    )
}

pub(crate) fn chosen_modifiers(items: &[Modifier]) -> Vec<ModifierChosen> {
    items.iter().map(Modifier::chosen).collect()
}

pub(crate) fn render_modifier_block(items: &[Modifier]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let _ = write!(
        out,
        "## Optional random modifiers for this shot\n\
         Treat these as a loose mood board, not mandatory additions. Use only what strengthens \
         the request and the camera story, and skip or soften any modifier that conflicts with \
         the request, with another modifier, with the outfit or lighting already described, or \
         with a believable amateur snapshot. Never force a modifier in. Keep the identity rules absolute.\n"
    );
    for item in items {
        let _ = writeln!(out, "- [{}/{}] {}", item.category, item.id, item.body);
    }
    out.trim().to_owned()
}
