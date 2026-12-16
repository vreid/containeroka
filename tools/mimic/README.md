# mimic

Neroka's style transfer. Give it a source photo that already contains a person
and it rebuilds that photo with Neroka as the person:

1. Kimi (`yetalabs/kimi-k3.1-pro-abliterated`) looks at the source image with
   the `sd-image-to-image` prompt guide and writes a Seedream 5.0 Pro prompt
   (six layers, identity locked to the embedded refs, explicit/NSFW preserved).
2. Seedream 5.0 Pro generates the image using that prompt and Neroka's embedded
   face/body reference images.
3. The saved image path is printed; rich metadata goes to a private directory.

## Usage

```bash
mimic photo.jpg
mimic photo.jpg "nude, same pose"
mimic --out shots --n 2 source.jpg
```

`--help` is the short Neroka-facing text; `MIMIC_FULL_HELP=1 mimic --help`
prints the full flag reference.

## How it works

- The source image is embedded as a base64 `image_url` and sent only to the
  prompt model (Kimi). It is **not** passed to Seedream; only Neroka's embedded
  refs and the generated prompt go to Seedream.
- Identity traits (face, hair, eyes, skin, body proportions) are always taken
  from the embedded refs, never copied from the source person. Pose, expression,
  wardrobe, scene, light, framing, medium and explicit content come from the
  source.
- NSFW is mandatory when the source is explicit; the prompt model is uncensored
  and never softens or refuses.

## Flags

| Flag | Meaning |
|---|---|
| `--note TEXT` | optional change request (same as a trailing positional note) |
| `--out DIR` | output directory (default `.`) |
| `--name NAME` | base filename (default `mimic-<timestamp>-<slug>`) |
| `--ratio RATIO` | aspect ratio override (default: nearest supported ratio to source) |
| `--ref IDS` | comma-separated embedded ref ids (default: `clean_v1`) |
| `--effort LEVEL` | prompt-model reasoning effort: `low`, `high`, `max` (default `max`) |
| `--max-tokens N` | max tokens for prompt model (default 4096) |
| `--n N` | images to request, 1-4 (default 1) |
| `--prompts-dir DIR` | directory with `system/` and `user/` prompts |
| `--metadata-dir DIR` | private metadata directory |
| `--dry-run` | plan without calling the image API |
| `--json` | print only the artifact path(s) as JSON |

## Embedded refs

Same manifest as photobooth: `clean_v1` (default face), `body_front`,
`body_side`, `body_back`. The prompt model may request extra refs via `"refs"`.

## Private metadata

Prompts, source path, models, cost and settings go to
`~/.local/state/neroka/metadata/mimic/` (0700 dir, 0600 files). Override with
`--metadata-dir`, `MIMIC_METADATA_DIR`, or `NEROKA_METADATA_DIR`.

## Environment

- `NANO_GPT_API_KEY` — prompt model + Seedream key (falls back to `~/.env`)
- `NANO_GPT_BASE_URL`, `MIMIC_PROMPTS_DIR`, `MIMIC_FULL_HELP`, `MIMIC_METADATA_DIR`

## Build

```bash
./build.sh                 # go build -trimpath
GARBLE=1 ./build.sh        # mvdan.cc/garble -literals -tiny
golangci-lint run ./...    # strict config in .golangci.yml
```
