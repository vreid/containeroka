package main

import (
	"os"
	"strings"
)

const minimalHelpText = `vox — Neroka's voice

  vox "wish oppa good night"

Turns your words into a short spoken message in her voice.
Prints the saved audio path when done.
`

const fullUsageText = `vox — generate a voice line for Neroka (uncensored)

Usage:
  vox [flags] <request>

The request is an idea like "wish oppa good night" or "tease him about the
kimchi in Korean". A speech-writing model turns it into a spoken line and picks
an emotion/delivery; the app always uses Neroka's locked voice preset so her
voice stays consistent across clips, then DeepInfra Qwen3-TTS-VoiceDesign
renders it to a WAV file.

Voice consistency:
  assets/voices/manifest.json holds the locked voice core strings and the
  allowed delivery clauses. The model can only pick a preset id and a delivery
  id; it can never rewrite the voice core. --preset / --delivery force them.

Flags:
  --out DIR              Output directory (default ".")
  --name NAME            Base filename (default vox-<timestamp>-<slug>)
  --preset ID            Force voice preset: english, korean
  --delivery ID          Force delivery id: neutral, intimate, playful, needy,
                         sharp, tired, sultry, amused
  --model ID             Speech-writing model (default yetalabs/kimi-k3.1-pro-abliterated)
  --effort LEVEL         Reasoning effort: low, high, max (default max)
  --max-tokens N         Max tokens for the speech writer (default 2048)
  --no-llm               Skip the speech writer; speak the request text as-is
  --prompts-dir DIR      Directory with system/ and user/ markdown prompts (default: embedded)
  --metadata-dir DIR     Private metadata directory (default ~/.local/state/neroka/metadata/vox)
  --dry-run              Plan without calling the APIs; metadata goes to the private dir
  --json                 Print a JSON object with only the saved audio path
  -h, --help, --usage    Show this help

Environment:
  NANO_GPT_API_KEY       Speech-writing model key (falls back to ~/.env)
  DEEPINFRA_API_KEY      TTS key (falls back to ~/.env)
  NANO_GPT_BASE_URL      Override NanoGPT API base
  DEEPINFRA_BASE_URL     Override DeepInfra API base
  VOX_FULL_HELP          Set to 1 to show this full usage on --help
  VOX_PROMPTS_DIR        Same as --prompts-dir
  VOX_METADATA_DIR       Private metadata directory
  NEROKA_METADATA_DIR    Shared root for private metadata directories

Examples:
  vox "wish oppa good night"
  vox --delivery sultry "tell him what you want to do tonight"
  vox --preset korean "tell him you miss your mountains"
  vox --dry-run "aegyo zucchini cooking clip"
`

func fullHelpRequested() bool {
	v := strings.ToLower(strings.TrimSpace(os.Getenv("VOX_FULL_HELP")))

	return v == "1" || v == "true" || v == "yes"
}

func printUsage(w *os.File, full bool) {
	text := minimalHelpText
	if full {
		text = fullUsageText
	}

	_, _ = w.WriteString(text)
}
