//! Short and full help text for loupe.

use std::env;

pub(crate) const MINIMAL_HELP_TEXT: &str = r#"loupe — Neroka's eyes

  loupe "what's she wearing?" photo.jpg

Looks at the image(s) with Kimi and tells you exactly what is in them.
Prints the answer. Ask a question or say nothing for a full description.
"#;

pub(crate) const FULL_USAGE_TEXT: &str = r#"loupe — describe any image for Neroka (uncensored)

Usage:
  loupe [flags] "<question>" <image> [<image>...]
  loupe [flags] <image> [<image>...]

Images are labelled Image 1, Image 2, ... in order. If you ask no question,
loupe gives a full description: what is happening, who is doing what, identity
and face, body/proportions/artifacts, pose/expression, outfit, framing, light.

Flags:
  --effort LEVEL         Kimi reasoning effort: low, high, max (default max)
  --model ID             Model id (default yetalabs/kimi-k3.1-pro-abliterated)
  --max-tokens N         Max answer tokens (default 2048)
  --prompts-dir DIR      Directory with system/ and user/ markdown prompts (default: embedded)
  --metadata-dir DIR     Private metadata directory (default ~/.local/state/neroka/metadata/loupe)
  --dry-run              Plan without calling the API; metadata goes to the private dir
  --json                 Print a JSON object with only the answer
  -h, --help, --usage    Show this help

Environment:
  NANO_GPT_API_KEY       API key (falls back to ~/.env)
  NANO_GPT_BASE_URL      Override API base (default https://api.nano-gpt.com)
  LOUPE_FULL_HELP        Set to 1 to show this full usage on --help
  LOUPE_PROMPTS_DIR      Same as --prompts-dir
  LOUPE_METADATA_DIR     Private metadata directory
  NEROKA_METADATA_DIR    Shared root for private metadata directories

Examples:
  loupe photo.jpg
  loupe "describe the expression and pose" photo.jpg
  loupe "compare Image 2 to Image 1's face" ref.jpg shot.jpg
"#;

pub(crate) fn full_help_requested() -> bool {
    let value = env::var("LOUPE_FULL_HELP")
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(value.as_str(), "1" | "true" | "yes")
}
