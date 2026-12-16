# photobooth

Neroka's photo booth, rewritten in Rust from the Go implementation.

`photobooth` takes a short request (for example `"me at a beach"`), asks Kimi
(`yetalabs/kimi-k3.1-pro-abliterated` on NanoGPT) for a Seedream 5.0 Pro prompt,
attaches Neroka's embedded face/body reference images, generates the finished
image, saves it, and prints the saved path.

## Build

```bash
cargo build --release
cargo clippy --all-targets -- -D warnings
cargo test
```

The binary is `target/release/photobooth`.

## Usage

```bash
photobooth "me at a beach"
photobooth --ratio 1:1 --out shots "spicy hoodie selfie"
photobooth --random-expression "morning in bed"
photobooth --dry-run --json "wearing my knit sweater"   # plan only
```

`--help` prints the short Neroka-facing text; `PHOTOBOOTH_FULL_HELP=1 photobooth --help`
prints the full flag reference. Flags are parsed with `clap`; prompts, refs and
modifiers are embedded with `rust-embed` and can be overridden at runtime with
`--prompts-dir`, `PHOTOBOOTH_PROMPTS_DIR`, and `PHOTOBOOTH_MODIFIERS_DIR`.

| Flag | Meaning |
|---|---|
| `--out DIR` | output directory (default `.`) |
| `--name NAME` | base filename; also the metadata sidecar base |
| `--ratio RATIO` | `1:1`, `16:9`, `9:16`, `3:2`, `2:3`, `4:3`, `3:4` (default `3:4`) |
| `--ref IDS` | comma-separated embedded reference ids (alias `--ref-ids`) |
| `--effort LEVEL` | prompt-model reasoning effort: `low`, `high`, `max` (default `max`) |
| `--provider NAME` | `nanogpt` (default) or `nanogpt-legacy` |
| `--prompts-dir DIR` | override the embedded prompt directory |
| `--metadata-dir DIR` | private metadata directory |
| `--expression TEXT` | force an expression |
| `--random-expression` | pick a random expression from the predefined set |
| `--no-modifiers` | disable random modifiers |
| `--modifiers-min N` / `--modifiers-max N` | modifier category range (default 2-4) |
| `--n N` | images to request (1-4) |
| `--dry-run` | plan only; no image API call |
| `--json` | print only artifact paths as JSON |

## Embedded assets

- `assets/prompts/system/*.md` and `assets/prompts/user/*.md` — numbered prompt fragments.
- `assets/refs/manifest.json` + reference JPEGs — embedded identity refs.
- `assets/modifiers/<category>/*.md` — random modifier pool.

## Prompt safety

Generated prompts are repaired, validated, and retried up to 3 times. The validator rejects:
- any visible or held phone/camera, or the word "selfie";
- underwear described as see-through, torn, cut out, pulled aside, or with a hole;
- a hand between the thighs unless it rests on the outside of intact fabric;
- partner body parts or implied second body in frame;
- a camera/DSLR/lens/tripod used as a prop the subject straddles, holds, or grinds on;
- invented hair colour, eye colour, or identity boilerplate (reference image carries her look);
- a missing believable camera story / placement sentence.

## Private metadata

Rich metadata (final prompt, raw request, model names, refs, modifiers, prompt
reasoning traces, image paths) is written only to a private `0700` directory with
`0600` files: `~/.local/state/neroka/metadata/photobooth/`. Override with
`--metadata-dir`, `PHOTOBOOTH_METADATA_DIR`, or `NEROKA_METADATA_DIR` (adds a
`photobooth` subdirectory). `--json` never prints metadata.

## API

- Prompt model: `POST $NANO_GPT_BASE_URL/api/v1/chat/completions`
- Image model: `POST $NANO_GPT_BASE_URL/api/v1/images` (or `/images/generations` for legacy)
- Key: `NANO_GPT_API_KEY` from env or `~/.env` (also accepts `NANOGPT_API_KEY`).
