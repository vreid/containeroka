# containeroka — Neroka in a hardened Alpine box.
#
# Custom ZeroClaw build (presence mode, no automatic Discord reactions, native
# photobooth/loupe/vox/reverie/mimic tools) + her six CLIs + her workspace.
#
#   cp .env.example .env && fill it in
#   docker compose up -d --build
#
# Only /workspace persists. See README.md.
ARG ZEROCLAW_REPO=https://github.com/zeroclaw-labs/zeroclaw.git
ARG ZEROCLAW_COMMIT=40066d6e96bda5908f211c26cfdf07f57733bdf5
ARG ZEROCLAW_SOURCE_SHA256=c1b3ff72c1aeceef5d38abb14a4d54dd3c46c9a9a57ed9d092a325ee695a5fbf
ARG PHOTOBOOTH_COMMIT=baade10db1f4473c0ae1bbc96c3c7bb788de92e3
ARG PHOTOBOOTH_SHA256=0a34158d2fedb3a2296f2e40e7953c78d4a49fad7d51ccf82d1f4438dd97e9e5
ARG LOUPE_COMMIT=3c55af3871820105be5aa170b42ef3eab4a5f601
ARG LOUPE_SHA256=124fc3221242bc2a4615bc5bef0254c3b1b83dba7f969240d6fa2da204d79ead
ARG MIMIC_COMMIT=3d358d16c28dba7e852d99f9741bc61419472872
ARG MIMIC_SHA256=ad20389835f1ed0977a2ea64eee2f5530608f87ef721b540613815090b887439
ARG VOX_COMMIT=d501adb788f5e7e20b36a3dd304f419ff90b94fe
ARG VOX_SHA256=9e44ac2cd00dec7975b8c579a0063532b1def4bec0d50bf3113f2e12e186125e
ARG REVERIE_COMMIT=adf2aecb2dc15c77c432a14f9151864be5040160
ARG REVERIE_SHA256=e1d13e35aa36260e22fa9952fe199fe27b274bedcab13c20618deffb9b2d308e
ARG MUSE_COMMIT=eaf620d923107df3ccedb5d23ed0f61386ad5ad4
ARG MUSE_SHA256=82f7ec607925fabc32ce98ee932a004d77824a2b2796f5098d3aadad9ce82813

# Base images pinned by tag + digest.
FROM golang:1.27-alpine3.23@sha256:f70850ef6ce341e8b6427f677049145d63c0b7ce002d4d7e3d464828b1b96dcd AS go-tools
WORKDIR /src
ARG MIMIC_COMMIT
ARG MIMIC_SHA256
ARG VOX_COMMIT
ARG VOX_SHA256
ARG REVERIE_COMMIT
ARG REVERIE_SHA256
RUN apk add --no-cache curl
# The Go tools use only the Go standard library plus urfave/cli; build them
# fully static so they run on any Alpine/musl host.
RUN set -eu; \
    mkdir -p /src /out; \
    for spec in \
        "mimic:${MIMIC_COMMIT}:${MIMIC_SHA256}" \
        "vox:${VOX_COMMIT}:${VOX_SHA256}" \
        "reverie:${REVERIE_COMMIT}:${REVERIE_SHA256}"; do \
        tool=$(printf '%s' "$spec" | cut -d: -f1); \
        commit=$(printf '%s' "$spec" | cut -d: -f2); \
        sha=$(printf '%s' "$spec" | cut -d: -f3); \
        url="https://github.com/vreid/${tool}/archive/${commit}.tar.gz"; \
        curl -fsSL --retry 3 -o "/tmp/${tool}.tar.gz" "$url"; \
        echo "${sha}  /tmp/${tool}.tar.gz" | sha256sum -c -; \
        mkdir -p "/src/$tool"; \
        tar -xzf "/tmp/${tool}.tar.gz" --strip-components=1 -C "/src/$tool"; \
        cd "/src/$tool"; \
        CGO_ENABLED=0 go build -trimpath -ldflags='-s -w' -o "/out/$tool" .; \
    done

FROM rust:1.98-alpine3.23@sha256:94a43bda4fd9b71fa3a74621c0982a646f83c7d1a3ba52bb4b7ddfd76d4dca93 AS rust-tools
WORKDIR /src
ARG PHOTOBOOTH_COMMIT
ARG PHOTOBOOTH_SHA256
ARG LOUPE_COMMIT
ARG LOUPE_SHA256
ARG MUSE_COMMIT
ARG MUSE_SHA256
RUN apk add --no-cache build-base cmake perl musl-dev curl
RUN set -eu; \
    mkdir -p /src /out; \
    for spec in \
        "photobooth-rs:${PHOTOBOOTH_COMMIT}:${PHOTOBOOTH_SHA256}" \
        "loupe-rs:${LOUPE_COMMIT}:${LOUPE_SHA256}" \
        "muse-rs:${MUSE_COMMIT}:${MUSE_SHA256}"; do \
        tool=$(printf '%s' "$spec" | cut -d: -f1); \
        commit=$(printf '%s' "$spec" | cut -d: -f2); \
        sha=$(printf '%s' "$spec" | cut -d: -f3); \
        url="https://github.com/vreid/${tool}/archive/${commit}.tar.gz"; \
        curl -fsSL --retry 3 -o "/tmp/${tool}.tar.gz" "$url"; \
        echo "${sha}  /tmp/${tool}.tar.gz" | sha256sum -c -; \
        mkdir -p "/src/$tool"; \
        tar -xzf "/tmp/${tool}.tar.gz" --strip-components=1 -C "/src/$tool"; \
        cd "/src/$tool"; \
        cargo build --release --locked; \
    done
RUN install -m 0755 /src/photobooth-rs/target/release/photobooth /out/photobooth \
    && install -m 0755 /src/loupe-rs/target/release/loupe /out/loupe \
    && install -m 0755 /src/muse-rs/target/release/muse /out/muse

# Custom ZeroClaw: upstream commit + Neroka patch (presence prompt, native
# tools, no reactions, attachment-marker cleanup).
FROM rust:1.98-alpine3.23@sha256:94a43bda4fd9b71fa3a74621c0982a646f83c7d1a3ba52bb4b7ddfd76d4dca93 AS zeroclaw
WORKDIR /app
ARG ZEROCLAW_COMMIT
ARG ZEROCLAW_SOURCE_SHA256
RUN apk add --no-cache build-base perl pkgconfig cmake curl git
COPY patches/zeroclaw-neroka.patch /tmp/zeroclaw-neroka.patch
RUN set -eu; \
    url="https://github.com/zeroclaw-labs/zeroclaw/archive/${ZEROCLAW_COMMIT}.tar.gz"; \
    curl -fsSL --retry 3 -o /tmp/zeroclaw.tar.gz "$url"; \
    echo "${ZEROCLAW_SOURCE_SHA256}  /tmp/zeroclaw.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/zeroclaw.tar.gz --strip-components=1 -C /app; \
    cd /app; \
    git init -q; \
    git apply --verbose /tmp/zeroclaw-neroka.patch
# The custom build needs only the Discord + webhook channels and the gateway
# (health endpoint). No browser, no coding CLIs, no SaaS tools.
RUN mkdir -p /out \
    && set -eu; \
    cd /app; \
    cargo build --release --locked --no-default-features \
        --features agent-runtime,channel-discord,channel-webhook,gateway \
        --bin zeroclaw; \
    install -m 0755 target/release/zeroclaw /out/zeroclaw

FROM alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2

# Runtime toolbox: curl/jq for the healthcheck, tini as PID 1, bash, ca-certs.
RUN apk add --no-cache bash ca-certificates curl jq tini tzdata su-exec

COPY --from=zeroclaw /out/zeroclaw /usr/local/bin/zeroclaw
COPY --from=go-tools /out/mimic /usr/local/bin/mimic
COPY --from=go-tools /out/vox /usr/local/bin/vox
COPY --from=go-tools /out/reverie /usr/local/bin/reverie
COPY --from=rust-tools /out/photobooth /usr/local/bin/photobooth
COPY --from=rust-tools /out/loupe /usr/local/bin/loupe
COPY --from=rust-tools /out/muse /usr/local/bin/muse
COPY rootfs/ /

RUN chmod 0755 /usr/local/bin/zeroclaw-entrypoint \
    && mkdir -p /out /workspace \
    && ln -s /workspace/.zeroclaw /root/.zeroclaw

ENV LANG=C.UTF-8 \
    TZ=UTC \
    HOME=/root \
    ZEROCLAW_CONFIG_DIR=/workspace/.zeroclaw \
    NEROKA_PRESENCE_MODE=1 \
    NEROKA_TOOLS_DIR=/usr/local/bin \
    NEROKA_METADATA_DIR=/root/.local/state/neroka/metadata \
    PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/workspace/.local/bin

WORKDIR /workspace

# Healthy = the daemon answers and Discord is connected. The presence build
# keeps `/health` public on the container loopback.
HEALTHCHECK --interval=60s --timeout=10s --start-period=90s --retries=3 \
    CMD curl -fsS --noproxy '*' --max-time 5 http://127.0.0.1:42617/health \
        | jq -e '.status == "ok" and (.runtime.components["channel:discord.neroka"].status == "ok")' > /dev/null

ENTRYPOINT ["/sbin/tini", "--", "/usr/local/bin/zeroclaw-entrypoint"]
CMD ["daemon"]
