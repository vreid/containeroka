# vox

Neroka's uncensored voice. Give it an idea ("wish oppa good night", "in Korean,
tell him how much you want him tonight") and it turns that into one spoken line
in her voice, then renders it to WAV with DeepInfra `Qwen/Qwen3-TTS-VoiceDesign`.

## Usage

```bash
vox "wish oppa good night"
vox "in Korean, tell oppa how much you miss him"
vox --out clips --delivery sultry "tell him what you want tonight"
vox --preset korean --dry-run "test"
```

`--help` is the short Neroka-facing text; `VOX_FULL_HELP=1 vox --help` prints
the full flag reference.

## How consistency is enforced

`assets/voices/manifest.json` contains the **locked voice core** for each
preset (`english`, `korean`) and the list of allowed **delivery** clauses
(`neutral`, `intimate`, `playful`, `needy`, `sharp`, `tired`, `sultry`,
`amused`). The Kimi speech-writer model only chooses `text`, a `preset` id and a
`delivery` id; it can never rewrite the voice core. The final TTS `voice` string
is composed by the app: locked core + delivery clause.

The core matches the voice that was locked in the export logs: low-register
warm alto, slightly smoky, dry/world-weary, composed, unhurried, intimate like
a late-night call, never cutesy, Gangwon province. Note the logs flagged that
"Korean woman in her early twenties" made Qwen sound childish, so it is
deliberately not in the core.

## Pipeline

1. Load voice manifest and numbered markdown prompts (`assets/prompts/system`,
   `assets/prompts/user`, embedded with `//go:embed`).
2. Kimi (`yetalabs/kimi-k3.1-pro-abliterated` on NanoGPT, `--effort max`) turns
   the request into `{"text", "preset", "delivery"}`.
3. Compose the voice design from the locked core + delivery clause.
4. `POST https://api.deepinfra.com/v1/inference/Qwen/Qwen3-TTS-VoiceDesign`
   with `{input, voice, language, response_format: "wav"}`; decode the
   base64/data-URL `audio` field, save `<base>.wav` and `<base>.json`.
5. Print the saved audio path.

## Flags

| Flag | Meaning |
|---|---|
| `--out DIR` | output directory (default `.`) |
| `--name NAME` | base filename (default `vox-<timestamp>-<slug>`) |
| `--preset ID` | force voice preset: `english`, `korean` |
| `--delivery ID` | force delivery id (`neutral`, `intimate`, `playful`, `needy`, `sharp`, `tired`, `sultry`, `amused`) |
| `--model ID` | speech-writing model (default `yetalabs/kimi-k3.1-pro-abliterated`) |
| `--effort LEVEL` | `low`, `high`, `max` (default `max`) |
| `--max-tokens N` | max tokens for speech writer (default 2048) |
| `--no-llm` | skip Kimi; speak the request text as-is |
| `--prompts-dir DIR` | directory with `system/` and `user/` prompts |
| `--dry-run` | print plan/prompts without API calls |
| `--json` | print JSON result object |

## Environment

- `NANO_GPT_API_KEY` — speech-writing model key (falls back to `~/.env`)
- `DEEPINFRA_API_KEY` — TTS key (falls back to `~/.env`)
- `NANO_GPT_BASE_URL`, `DEEPINFRA_BASE_URL` — API base overrides
- `VOX_PROMPTS_DIR`, `VOX_FULL_HELP`

## Private metadata

Rich metadata (prompts, models, settings, modifiers/traces, exact paths) is never written next to
the artifact and never printed by `--json`; stdout only exposes the artifact path(s). Metadata goes
to a private `0700` directory with `0600` files, default
`~/.local/state/neroka/metadata/vox/`. Override with `--metadata-dir DIR`,
`VOX_METADATA_DIR`, or shared `NEROKA_METADATA_DIR` (creates one subdirectory per tool).
Keep that directory outside the agent workspace / allowed roots.

## Build

```bash
./build.sh                 # go build -trimpath
GARBLE=1 ./build.sh        # mvdan.cc/garble -literals -tiny
golangci-lint run ./...    # strict config in .golangci.yml
```
