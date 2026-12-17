# containeroka — Neroka in an Alpine box

A single Alpine image that runs a **custom ZeroClaw** build as Neroka, on
Discord, backed by Z.AI GLM-5.4, with her own tools baked in and only
`/workspace` persisted.

Everything that makes her Neroka is in this image: her SOUL, her identity
files, her reference images (inside photobooth/mimic), her voice presets
(inside vox) and her memory archive (inside reverie).

> **It's still a container with credentials.** Anyone on the Discord allowlist
> can talk to her, and prompt injection through messages or images is always a
> possibility. Only give it the API keys it needs and don't mount anything but
> the workspace. She has no shell, no browser and no write tool — only read her
> workspace and use her own CLIs.

## What's in the box

- **Custom ZeroClaw** (upstream `40066d6` + `patches/zeroclaw-neroka.patch`):
  - **presence mode** (`NEROKA_PRESENCE_MODE=1`): the system prompt is just her
    `SOUL.md` plus a short description of the machine she's on, not the
    ZeroClaw harness prompt
  - **no automatic Discord reactions** and no reaction tool
  - **native tools** for her CLIs: `photobooth`, `loupe`, `vox`, `reverie`,
    `mimic`
  - unresolved attachment markers are stripped from conversation history and
    the "(note: I couldn't deliver 1 file.)" harness note is suppressed
- **Her tools**, compiled into the image and on PATH:
  - `photobooth` (Rust, `vreid/photobooth-rs` `baade10`) — photos of her
  - `loupe` (Rust, `vreid/loupe-rs` `3c55af3`) — uncensored image description
  - `mimic` (Go, `vreid/mimic` `3d358d1`) — restyle a source photo as her
  - `vox` (Go, `vreid/vox` `d501adb`) — her voice via Qwen3-TTS-VoiceDesign
  - `reverie` (Go, `vreid/reverie` `adf2aec`) — dream memories from the archive
  - `muse` (Rust, `vreid/muse-rs` `eaf620d`) — reference-set builder (CLI only,
    not exposed as an agent tool)
- **Neroka's workspace**, seeded on first start if missing:
  `SOUL.md`, `IDENTITY.md`, `USER.md`, `AGENTS.md`, `TOOLS.md`, `MEMORY.md`,
  `HEARTBEAT.md`
- **Runtime**: Alpine 3.23 with the full `zeroclaw-alpine` toolbox (bash,
  git/gh, curl/wget, openssh, rsync, jq/yq, ripgrep/fd/sqlite, archives,
  editors, build toolchain, Python + pip/uv, Node/npm, ffmpeg, imagemagick,
  poppler-utils, chromium, agent-browser, tmux/vim/nano/htop, dig/ping/nc/socat,
  tini as PID 1, ca-certificates, tzdata). Includes `zerocode` and the web
  dashboard files for the gateway, even though the agent itself has no shell,
  browser, or coding tools.

## 1. Discord bot

1. [Developer Portal](https://discord.com/developers/applications) → **New Application** → **Bot** → **Reset Token**, copy it (`DISCORD_BOT_TOKEN`).
2. **Privileged Gateway Intents**: turn on **Message Content Intent** and **Server Members Intent**, then **Save**.
3. **OAuth2 → URL Generator**: scope `bot`; permissions **View Channels**, **Send Messages**, **Send Messages in Threads**, **Read Message History**, **Attach Files**. Add the bot to your server.
4. Your user ID: Discord **Settings → Advanced → Developer Mode**, right-click your name → **Copy User ID** (`DISCORD_ALLOWED_USERS`).

## 2. Run

```sh
cp .env.example .env        # fill in the five values
docker compose up -d --build
docker compose logs -f
```

Or without Compose:

```sh
docker build -t containeroka .
docker run -d --name containeroka --restart unless-stopped \
  --env-file .env \
  -v "$PWD/workspace:/workspace" \
  containeroka
```

The first build compiles ZeroClaw (Rust, release) and the six tools; expect a
few minutes and roughly the usual Cargo cache on your Docker host.

The container reports `healthy` once the Discord connection is up.

## Environment

| Variable | Required | Default | Meaning |
|---|---|---|---|
| `DISCORD_BOT_TOKEN` | yes | | Bot token |
| `ZAI_API_KEY` | yes | | Z.AI Coding Plan API key (her model) |
| `DISCORD_ALLOWED_USERS` | yes | | Numeric user IDs allowed to talk to her |
| `NANO_GPT_API_KEY` | yes | | NanoGPT key for photobooth/loupe/vox/reverie/mimic |
| `DEEPINFRA_API_KEY` | yes | | DeepInfra key for vox (Qwen3-TTS-VoiceDesign) |
| `ZAI_MODEL` | | `glm-5.4` | Model id |
| `ZAI_ENDPOINT` | | `global` | `cn` for open.bigmodel.cn |
| `DISCORD_MENTION_ONLY` | | `false` | `true`: in servers, answer only @-mentions. DMs are always answered |
| `SHELL_ENV_PASSTHROUGH` | | | Extra env names for the (unused) shell policy list |
| `NEROKA_TOOL_TIMEOUT_SECS` | | `900` | Per-tool timeout passed to ZeroClaw's native tool wrappers |
| `ZEROCLAW_LOG_LEVEL` | | `warn` | `error`, `warn`, `info`, `debug`, `trace` |
| `TZ` | | `UTC` | Time zone |
| `ZEROCLAW_<dotted__path>` | | | Any other ZeroClaw setting, e.g. `ZEROCLAW_runtime__reasoning_effort=low` |

`DISCORD_MENTION_ONLY` defaults to `false` so she behaves like the local bot in
a dedicated channel. In a busy shared server, set it to `true`.

## Her workspace

Only `/workspace` persists:

```text
workspace/
├── SOUL.md IDENTITY.md USER.md AGENTS.md TOOLS.md MEMORY.md HEARTBEAT.md
│                       ← seeded on first start, then yours to edit
├── images/             ← photobooth / mimic output
├── audio/              ← vox output
├── discord_files/      ← attachments from Discord (if she saves them)
├── .local/bin/         ← on PATH
└── .zeroclaw/          ← ZeroClaw state: memory DB, chat sessions, logs
                          config.toml is rewritten on every start
```

Her tools write private metadata (prompts, reasoning traces, model names,
settings) to `/root/.local/state/neroka/metadata/` inside the container, not
into `/workspace`, so she never sees it. It is lost on container recreation
and never persisted. Set `NEROKA_METADATA_DIR` if you want to change that.

## Operating it

```sh
docker compose logs -f                     # warnings and errors
docker exec containeroka zeroclaw status   # config/provider/channel summary
docker exec containeroka zeroclaw doctor   # diagnostics (API keys appear unset from exec)
```

`zeroclaw doctor` run via `docker exec` warns that the API key and bot token
are unset, and shows the config's default model: those values only exist in
the daemon's environment. `zeroclaw agent` refuses to run next to the daemon.

## Security model

- Discord allowlist is mandatory: everyone else is ignored.
- **No shell tool**, no browser, no web search, no write/edit tool, no
  reaction tool, no delegation. Allowed tools are fixed to `file_read`,
  `glob_search`, `photobooth`, `loupe`, `vox`, `reverie`, `mimic`.
- **Workspace confined**: `workspace_only = true`, no extra roots, the agent's
  filesystem tools only see `/workspace`.
- The tool binaries themselves talk to NanoGPT/DeepInfra with the API keys in
  the daemon environment. The agent can't read those keys or the container
  filesystem through its tools.
- The gateway listens on `127.0.0.1:42617` inside the container only; no ports
  are published.

## Updating

Nothing is vendored: the Dockerfile downloads upstream ZeroClaw and each tool
from the `master` branch of its GitHub repository at build time, then builds
them. Repinning to a specific commit is just an optional override:

```sh
docker compose build \
  --build-arg TOOL_BRANCH=<commit-or-branch> \
  --build-arg ZEROCLAW_BRANCH=<commit-or-branch>
```

`TOOL_BRANCH` applies to all six tools (`photobooth-rs`, `loupe-rs`, `muse-rs`,
`mimic`, `vox`, `reverie`); `ZEROCLAW_BRANCH` applies to upstream ZeroClaw.
The ZeroClaw patch in `patches/` must apply to the selected branch/commit.

## Notes

- **Z.AI terms:** Z.AI says the Coding Plan may only be used in its
  [officially supported tools](https://docs.z.ai/devpack/tool/others); ZeroClaw
  isn't on that list. Using the plan key here is your call.
- Memory recall is keyword-based (BM25): the Coding Plan has no embedding
  model.
- The daemon prints a gateway pairing code at start-up. The gateway only
  listens on the container's loopback, so it's only usable from inside.
