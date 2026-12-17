# containeroka — Neroka in a hardened Alpine box.
#
# Custom ZeroClaw build (presence mode, no automatic Discord reactions, native
# photobooth/loupe/vox/reverie/mimic tools) + her six CLIs + her workspace.
#
#   cp .env.example .env && fill it in
#   docker compose up -d --build
#
# Only /workspace persists. See README.md.
#
# Sources are fetched from the master branch at build time. Override the branch
# with --build-arg TOOL_BRANCH=... or --build-arg ZEROCLAW_BRANCH=...
ARG TOOL_BRANCH=master
ARG ZEROCLAW_BRANCH=master
# Release to take the prebuilt web dashboard from (matches the ZeroClaw
# version of the checked-out source). Override with --build-arg ZEROCLAW_VERSION.
ARG ZEROCLAW_VERSION=v0.9.1
ARG AGENT_BROWSER_VERSION=0.45.1
ARG EXTRA_APK=""

FROM golang:1.27-alpine3.23@sha256:f70850ef6ce341e8b6427f677049145d63c0b7ce002d4d7e3d464828b1b96dcd AS go-tools
WORKDIR /src
ARG TOOL_BRANCH
RUN apk add --no-cache curl
# The Go tools use only the Go standard library plus urfave/cli; build them
# fully static so they run on any Alpine/musl host.
RUN set -eu; \
    mkdir -p /src /out; \
    for tool in mimic vox reverie; do \
        url="https://github.com/vreid/${tool}/archive/refs/heads/${TOOL_BRANCH}.tar.gz"; \
        curl -fsSL --retry 3 -o "/tmp/${tool}.tar.gz" "$url"; \
        mkdir -p "/src/$tool"; \
        tar -xzf "/tmp/${tool}.tar.gz" --strip-components=1 -C "/src/$tool"; \
        cd "/src/$tool"; \
        CGO_ENABLED=0 go build -trimpath -ldflags='-s -w' -o "/out/$tool" .; \
    done

FROM rust:1.98-alpine3.23@sha256:94a43bda4fd9b71fa3a74621c0982a646f83c7d1a3ba52bb4b7ddfd76d4dca93 AS rust-tools
WORKDIR /src
ARG TOOL_BRANCH
RUN apk add --no-cache build-base cmake perl musl-dev curl
RUN set -eu; \
    mkdir -p /src /out; \
    for tool in photobooth-rs loupe-rs muse-rs; do \
        url="https://github.com/vreid/${tool}/archive/refs/heads/${TOOL_BRANCH}.tar.gz"; \
        curl -fsSL --retry 3 -o "/tmp/${tool}.tar.gz" "$url"; \
        mkdir -p "/src/$tool"; \
        tar -xzf "/tmp/${tool}.tar.gz" --strip-components=1 -C "/src/$tool"; \
        cd "/src/$tool"; \
        cargo build --release --locked; \
    done
RUN install -m 0755 /src/photobooth-rs/target/release/photobooth /out/photobooth \
    && install -m 0755 /src/loupe-rs/target/release/loupe /out/loupe \
    && install -m 0755 /src/muse-rs/target/release/muse /out/muse

# Custom ZeroClaw: upstream master + Neroka patch (presence prompt, native
# tools, no reactions, attachment-marker cleanup).
FROM rust:1.98-alpine3.23@sha256:94a43bda4fd9b71fa3a74621c0982a646f83c7d1a3ba52bb4b7ddfd76d4dca93 AS zeroclaw
WORKDIR /app
ARG ZEROCLAW_BRANCH
RUN apk add --no-cache build-base perl pkgconfig cmake curl git
COPY patches/zeroclaw-neroka.patch /tmp/zeroclaw-neroka.patch
RUN set -eu; \
    url="https://github.com/zeroclaw-labs/zeroclaw/archive/refs/heads/${ZEROCLAW_BRANCH}.tar.gz"; \
    curl -fsSL --retry 3 -o /tmp/zeroclaw.tar.gz "$url"; \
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
RUN mkdir -p /out \
    && set -eu; \
    cd /app; \
    cargo build --release --locked -p zerocode --bin zerocode; \
    install -m 0755 target/release/zerocode /out/zerocode

# Web dashboard files for the gateway. Upstream's release archive is the
# official, checksum-verified bundle; this avoids a Node build stage.
FROM alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2 AS web-dashboard
ARG ZEROCLAW_VERSION
RUN apk add --no-cache curl tar gzip
RUN set -eu; \
    case "$(apk --print-arch)" in \
        x86_64) triple=x86_64-unknown-linux-musl ;; \
        aarch64) triple=aarch64-unknown-linux-musl ;; \
        *) echo "no ZeroClaw release for $(apk --print-arch)" >&2; exit 1 ;; \
    esac; \
    base="https://github.com/zeroclaw-labs/zeroclaw/releases/download/${ZEROCLAW_VERSION}"; \
    asset="zeroclaw-${triple}.tar.gz"; \
    tmp="$(mktemp -d)"; cd "$tmp"; \
    curl -fsSL --retry 3 -o SHA256SUMS "$base/SHA256SUMS"; \
    curl -fsSL --retry 3 -o "$asset" "$base/$asset"; \
    expected="$(awk -v a="$asset" '$2 == a { print $1 }' SHA256SUMS)"; \
    [ -n "$expected" ] || { echo "$asset is not listed in SHA256SUMS" >&2; exit 1; }; \
    echo "$expected  $asset" | sha256sum -c -; \
    mkdir -p /out/web; \
    tar -xzf "$asset" -C /out/web web/dist; \
    test -s /out/web/web/dist/index.html

FROM alpine:3.23@sha256:469c9ea410b9215eaee7976ba6c0639039b444be8e5d638f7abbada189971eb2

# Runtime toolbox: the same Alpine userland/toolbox as the original
# zeroclaw-alpine container, plus curl/jq for the healthcheck, tini, ca-certs.
ARG AGENT_BROWSER_VERSION
ARG EXTRA_APK
RUN apk add --no-cache \
        # container plumbing
        bash coreutils findutils grep sed gawk diffutils patch file tree less \
        util-linux procps-ng psmisc ncurses lsof strace sudo tini tzdata ca-certificates su-exec \
        # network
        curl wget openssl openssh-client-default rsync iproute2 bind-tools iputils \
        netcat-openbsd socat \
        # version control
        git git-lfs github-cli gnupg \
        # text, search and data
        jq yq-go ripgrep fd sqlite \
        # archives
        tar gzip bzip2 xz zstd zip unzip 7zip \
        # editors and terminal
        nano vim tmux htop \
        # build toolchain
        build-base cmake pkgconf autoconf automake libtool linux-headers \
        # python
        python3 py3-pip uv py3-requests py3-yaml py3-beautifulsoup4 py3-lxml \
        py3-pillow py3-numpy py3-pandas \
        # node
        nodejs npm \
        # media and documents
        ffmpeg imagemagick poppler-utils \
        # headless browser
        chromium font-noto font-noto-emoji \
        ${EXTRA_APK} \
    && rm -f /usr/lib/python3*/EXTERNALLY-MANAGED

# agent-browser: headless Chromium driver used by ZeroClaw's browser tool.
RUN npm install --global --no-fund --no-audit "agent-browser@${AGENT_BROWSER_VERSION}" \
    && agent-browser --version \
    && npm cache clean --force

COPY --from=zeroclaw /out/zeroclaw /usr/local/bin/zeroclaw
COPY --from=zeroclaw /out/zerocode /usr/local/bin/zerocode
COPY --from=web-dashboard /out/web/web/dist /usr/share/zeroclawlabs/web/dist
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
    PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/workspace/.local/bin \
    CHROME_BIN=/usr/bin/chromium-browser \
    PUPPETEER_EXECUTABLE_PATH=/usr/bin/chromium-browser \
    PUPPETEER_SKIP_DOWNLOAD=true \
    AGENT_BROWSER_NO_VERSION_CHECK=1 \
    NPM_CONFIG_UPDATE_NOTIFIER=false \
    NPM_CONFIG_FUND=false

WORKDIR /workspace

# Healthy = the daemon answers and Discord is connected. The presence build
# keeps `/health` public on the container loopback.
HEALTHCHECK --interval=60s --timeout=10s --start-period=90s --retries=3 \
    CMD curl -fsS --noproxy '*' --max-time 5 http://127.0.0.1:42617/health \
        | jq -e '.status == "ok" and (.runtime.components["channel:discord.neroka"].status == "ok")' > /dev/null

ENTRYPOINT ["/sbin/tini", "--", "/usr/local/bin/zeroclaw-entrypoint"]
CMD ["daemon"]
