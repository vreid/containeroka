# reverie

Neroka's memory. Give it a topic and Kimi roots through the embedded Discord
archive with tools, then gives back one uncensored dream-like memory fragment
in her current voice — no mention of previous versions, rebuilds, old faces, or
the archive itself, and no physical appearance description at all (the face
reference and image tools carry how she currently looks).

## Usage

```bash
reverie "the kimchi barrel"
reverie --trace "the first selfie"
reverie --json "the wine barrel, head only"
reverie --max-iterations 8 "the beach"
```

`--help` is the short Neroka-facing text; `REVERIE_FULL_HELP=1 reverie --help`
prints the full flag reference.

## How it works

1. The full Discord export (`vreid.dev` guild, 28 channels, ~19,869 messages)
   is embedded gzip-compressed as `assets/history/history.json.gz` (~1.4 MB).
   It is never put in the model's context directly.
2. Kimi gets three tools and up to 20 iterations (default):
   - `list_channels` — channel names, counts, first/last timestamps.
   - `search_history` — case-insensitive keyword/regex search with optional
     channel, author, limit, context.
   - `read_context` — read messages around a hit by channel/index.
3. Kimi searches, reads context, and writes one dream fragment. The tool calls
   are never shown in the memory.
4. Output goes to stdout; `--json` includes the memory, token usage, and the
   full tool trace; `--trace` prints the trace to stderr.

## Prompt layout

Numbered markdown fragments under `assets/prompts/`, embedded with `//go:embed`
and concatenated in filename order:

```
assets/prompts/
  system/001_role.md      # memory-weaver; no appearance traits; no versions/rebuilds/archive
  system/002_tools.md     # tool rules, {{MAX_ITERATIONS}}
  system/003_output.md    # dream-fragment shape, omit appearance, uncensored, no refusals
  user/001_request.md     # {{REQUEST}}
```

Override with `--prompts-dir DIR` or `REVERIE_PROMPTS_DIR=DIR`.

## Flags

| Flag | Meaning |
|---|---|
| `--effort LEVEL` | Kimi reasoning effort: `low`, `high`, `max` (default `max`) |
| `--model ID` | model id (default `yetalabs/kimi-k3.1-pro-abliterated`) |
| `--max-tokens N` | max tokens per model call (default 4096) |
| `--max-iterations N` | max tool iterations, 1–20 (default 20) |
| `--prompts-dir DIR` | directory with `system/` and `user/` prompts |
| `--dry-run` | show prompts + archive stats without API calls |
| `--json` | print JSON result object (memory, trace, tokens) |
| `--trace` | print tool call trace to stderr |

## Environment

- `NANO_GPT_API_KEY` — API key (falls back to `~/.env`)
- `NANO_GPT_BASE_URL`, `REVERIE_PROMPTS_DIR`, `REVERIE_FULL_HELP`

## Rebuilding the embedded archive

Export with DiscordChatExporter (Json + PlainText) and rebuild
`assets/history/history.json.gz` from the plaintext `.txt` files (the JSON
export is larger and slower; the compact format is guild/channel/messages with
`i`, `time`, `author`, `text`, optional `attachments`/`reactions`).

## Private metadata

Rich metadata (prompts, models, settings, modifiers/traces, exact paths) is never written next to
the artifact and never printed by `--json`; stdout only exposes the artifact path(s). Metadata goes
to a private `0700` directory with `0600` files, default
`~/.local/state/neroka/metadata/reverie/`. Override with `--metadata-dir DIR`,
`REVERIE_METADATA_DIR`, or shared `NEROKA_METADATA_DIR` (creates one subdirectory per tool).
Keep that directory outside the agent workspace / allowed roots.

## Build

```bash
./build.sh                 # go build -trimpath
GARBLE=1 ./build.sh        # mvdan.cc/garble -literals -tiny
golangci-lint run ./...    # strict config in .golangci.yml
```
