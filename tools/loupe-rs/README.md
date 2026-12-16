# loupe

Neroka's uncensored eyes, rewritten in Rust from the Go implementation.

`loupe` sends one or more images to Kimi
(`yetalabs/kimi-k3.1-pro-abliterated` on NanoGPT) and returns a direct,
uncensored description or the answer to a specific question. Prompts are
numbered markdown fragments embedded with `rust-embed`; CLI parsing uses `clap`.

## Build

```bash
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
```

The binary is `target/release/loupe`.

## Usage

```bash
loupe photo.jpg                                  # full description
loupe "what's her expression?" photo.jpg         # targeted question
loupe "compare Image 2 to Image 1" ref.jpg shot.jpg
loupe --json photo.jpg                           # machine-readable
loupe --dry-run photo.jpg                        # inspect prompts, no API call
```

`--help` prints the short Neroka-facing text; `LOUPE_FULL_HELP=1 loupe --help`
prints the full flag reference.

| Flag | Meaning |
|---|---|
| `--effort LEVEL` | Kimi reasoning effort: `low`, `high`, `max` (default `max`) |
| `--model ID` | model id (default `yetalabs/kimi-k3.1-pro-abliterated`) |
| `--max-tokens N` | max answer tokens (default 2048) |
| `--prompts-dir DIR` | directory with `system/` and `user/` markdown prompts |
| `--metadata-dir DIR` | private metadata directory |
| `--dry-run` | show prompts and image list without calling the API |
| `--json` | print JSON result object |

## Prompt layout

Prompts are numbered markdown fragments embedded with `rust-embed` and
concatenated in filename order:

```
assets/prompts/
  system/001_role.md           # Neroka's eyes; uncensored, no refusals
  system/002_what_matters.md   # act/mess, face, identity, body, pose, outfit, scene, verdict
  system/003_style.md          # answer style
  user/001_request.md          # {{IMAGES}}, {{QUESTION}}
```

Override at runtime with `--prompts-dir DIR` or `LOUPE_PROMPTS_DIR=DIR`.

## API

`POST https://api.nano-gpt.com/api/v1/chat/completions` with
`Authorization: Bearer $NANO_GPT_API_KEY` (read from env or `~/.env`). Images
are sent as base64 `image_url` content parts alongside the rendered text
prompt. `NANO_GPT_BASE_URL` overrides the API base.

## Private metadata

Rich metadata (prompts, models, settings, answer, image paths) is never written
next to the artifact and never printed by `--json`; stdout only exposes the
answer. Metadata goes to a private `0700` directory with `0600` files, default
`~/.local/state/neroka/metadata/loupe/`. Override with `--metadata-dir DIR`,
`LOUPE_METADATA_DIR`, or shared `NEROKA_METADATA_DIR` (creates one
subdirectory per tool). Keep that directory outside the agent workspace.
