#!/usr/bin/env bash
set -euo pipefail

# Builds reverie. Set GARBLE=1 to obfuscate symbols and string literals with
# mvdan.cc/garble (https://github.com/burrowers/garble). Requires garble on PATH
# (go install mvdan.cc/garble@latest).

cd "$(dirname "$0")"
GO=${GO:-/usr/local/go/bin/go}
OUT=${OUT:-reverie}

if [[ "${GARBLE:-0}" == "1" || "${GARBLE:-0}" == "true" ]]; then
  GARBLE_BIN=${GARBLE_BIN:-$(command -v garble || echo "$HOME/go/bin/garble")}
  if [[ ! -x "$GARBLE_BIN" ]]; then
    echo "build.sh: garble not found; install with: $GO install mvdan.cc/garble@latest" >&2
    exit 1
  fi
  "$GARBLE_BIN" -literals -tiny build -trimpath -ldflags="-s -w" -o "$OUT" .
else
  "$GO" build -trimpath -ldflags="-s -w" -o "$OUT" .
fi

echo "built $OUT"
