//! Minimal and full help text for photobooth.

use std::env;

pub(crate) const MINIMAL_HELP_TEXT: &str = r#"photobooth — Neroka's photo booth

  photobooth "me at a beach"

Takes your words, picks the right look, and saves one finished picture.
Prints the saved path when done.
"#;

pub(crate) const FULL_USAGE_TEXT: &str = r#"photobooth — turn a short request into a finished Neroka photo

Usage:
  photobooth [flags] <request>

The request is a plain phrase like "me at a beach". The app embeds Neroka's
reference image(s), asks a prompt-writing model to turn your words into a
Seedream 5.0 Pro prompt, and saves the finished image.

Flags:
  --out DIR              Output directory (default ".")
  --name NAME            Base filename (default photobooth-<timestamp>-<slug>)
  --ratio RATIO          Aspect ratio: 1:1, 16:9, 9:16, 3:2, 2:3, 4:3, 3:4 (default 3:4)
  --ref IDS              Comma-separated embedded ref ids (default: manifest default)
  --effort LEVEL         Prompt model reasoning effort: low, high, max (default max)
  --provider NAME        Image endpoint: nanogpt, nanogpt-legacy (default nanogpt)
  --prompts-dir DIR      Directory with system/ and user/ markdown prompts (default: embedded)
  --metadata-dir DIR     Private metadata directory (default ~/.local/state/neroka/metadata/photobooth)
  --expression TEXT      Force an expression instead of letting the model choose
  --random-expression    Pick a random expression from the predefined set
  --no-modifiers         Disable random modifiers
  --modifiers-min N      Minimum modifier categories to pick (default 2)
  --modifiers-max N      Maximum modifier categories to pick (default 4)
  --n N                  Images to request, 1-4 (default 1)
  --dry-run              Plan without calling the image API; metadata goes to the private dir
  --json                 Print a JSON object with only the artifact path(s)
  -h, --help, --usage    Show this help

Environment:
  NANO_GPT_API_KEY       Prompt model + NanoGPT image key (falls back to ~/.env)
  NANO_GPT_BASE_URL      Override API base (default https://api.nano-gpt.com)
  PHOTOBOOTH_FULL_HELP   Set to 1 to show this full usage on --help
  PHOTOBOOTH_PROMPTS_DIR Same as --prompts-dir
  PHOTOBOOTH_MODIFIERS_DIR Override embedded modifiers directory
  PHOTOBOOTH_METADATA_DIR  Private metadata directory
  NEROKA_METADATA_DIR      Shared root for private metadata directories

Examples:
  photobooth "me at a beach"
  photobooth --ratio 1:1 --out shots "spicy hoodie selfie"
  photobooth --random-expression "morning in bed"
"#;

pub(crate) fn full_help_requested() -> bool {
    match env::var("PHOTOBOOTH_FULL_HELP") {
        Ok(value) => {
            let value = value.trim().to_ascii_lowercase();
            !value.is_empty() && value != "0" && value != "false"
        }
        Err(_) => false,
    }
}
