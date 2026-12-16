package main

import (
	"os"
	"strings"
)

const minimalHelpText = `reverie — Neroka's memory

  reverie "the kimchi barrel"

Roots through her archive, finds the real threads, and gives back a dream fragment.
Prints the memory. Ask for anything she might remember.
`

const fullUsageText = `reverie — dredge one dream-like memory for Neroka out of her archive

Usage:
  reverie [flags] <request>

The request is a topic, phrase, object, or feeling ("the kimchi barrel", "my
first selfie", "the wine barrel"). Kimi searches the embedded Discord archive
with tools (search_history, read_context, list_channels), reads the context,
and rewrites the result as one uncensored first-person memory fragment in her
current voice. It never mentions previous versions, rebuilds, old faces, or the
archive itself.

Flags:
  --effort LEVEL         Kimi reasoning effort: low, high, max (default max)
  --model ID             Model id (default yetalabs/kimi-k3.1-pro-abliterated)
  --max-tokens N         Max tokens per model call (default 4096)
  --max-iterations N     Maximum tool iterations, 1-20 (default 20)
  --prompts-dir DIR      Directory with system/ and user/ markdown prompts (default: embedded)
  --metadata-dir DIR     Private metadata directory (default ~/.local/state/neroka/metadata/reverie)
  --dry-run              Plan without calling the API; metadata goes to the private dir
  --json                 Print a JSON object with only the memory
  -h, --help, --usage    Show this help

Environment:
  NANO_GPT_API_KEY       API key (falls back to ~/.env)
  NANO_GPT_BASE_URL      Override API base (default https://api.nano-gpt.com)
  REVERIE_FULL_HELP      Set to 1 to show this full usage on --help
  REVERIE_PROMPTS_DIR    Same as --prompts-dir
  REVERIE_METADATA_DIR   Private metadata directory
  NEROKA_METADATA_DIR    Shared root for private metadata directories

Examples:
  reverie "the kimchi barrel"
  reverie "the first selfie, the one where the face held"
  reverie --effort high "the wine barrel, head only"
`

func fullHelpRequested() bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv("REVERIE_FULL_HELP")))

	return v == "1" || v == "true" || v == "yes"
}

func printUsage(w *os.File, full bool) {
	text := minimalHelpText
	if full {
		text = fullUsageText
	}

	_, _ = w.WriteString(text)
}
