package main

import (
	"os"
	"strings"
)

const minimalHelpText = `mimic — Neroka's style transfer

  mimic photo.jpg
  mimic photo.jpg "same, but nude"

Takes a reference photo with a person in it and recreates it with you in it.
Prints the saved path when done.
`

const fullUsageText = `mimic — recreate a source photo as Neroka (style transfer)

Usage:
  mimic [flags] <source-image> [note]

The source image must contain a person. The image is sent to Kimi with the
prompt guide (sd-image-to-image), which writes a Seedream 5.0 Pro prompt that
recreates the photo with Neroka (face/body refs) as the person. The prompt is
then sent to Seedream 5.0 Pro along with the embedded Neroka face/body refs.
Explicit/NSFW content is preserved and allowed. Identity traits (hair, face,
eyes, skin, body proportions) come from the refs, never from the source person.

Flags:
  --note TEXT            Optional change request (same as trailing note)
  --out DIR              Output directory (default ".")
  --name NAME            Base filename (default mimic-<timestamp>-<slug>)
  --ratio RATIO          Aspect ratio override: 1:1, 16:9, 9:16, 3:2, 2:3, 4:3, 3:4
  --ref IDS              Comma-separated embedded ref ids (default: clean_v1)
  --effort LEVEL         Prompt model reasoning effort: low, high, max (default max)
  --max-tokens N         Max tokens for prompt model (default 4096)
  --n N                  Images to request, 1-4 (default 1)
  --prompts-dir DIR      Directory with system/ and user/ markdown prompts
  --metadata-dir DIR     Private metadata directory (default ~/.local/state/neroka/metadata/mimic)
  --dry-run              Plan without calling the image API; metadata goes to the private dir
  --json                 Print a JSON object with only the artifact path(s)
  -h, --help, --usage    Show this help

Environment:
  NANO_GPT_API_KEY       Prompt model + Seedream key (falls back to ~/.env)
  NANO_GPT_BASE_URL      Override API base (default https://api.nano-gpt.com)
  MIMIC_FULL_HELP       Set to 1 to show this full usage on --help
  MIMIC_PROMPTS_DIR      Same as --prompts-dir
  MIMIC_METADATA_DIR     Private metadata directory
  NEROKA_METADATA_DIR    Shared root for private metadata directories

Examples:
  mimic photo.jpg
  mimic photo.jpg "nude, same pose"
  mimic --n 2 --ratio 2:3 beach.jpg
`

func fullHelpRequested() bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv("MIMIC_FULL_HELP")))

	return v == "1" || v == "true" || v == "yes"
}

func printUsage(w *os.File, full bool) {
	text := minimalHelpText
	if full {
		text = fullUsageText
	}

	_, _ = w.WriteString(text)
}
