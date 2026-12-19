#!/bin/sh
# Rebuilds the embedded fonts: Noto Sans Medium and Bold cut to Latin plus the marks the UI uses.
# Source: Arch package noto-fonts (/usr/share/fonts/noto). Needs uv (uvx) for fonttools.
set -eu
out="$(cd "$(dirname "$0")/../crates/ink-ui/fonts" && pwd)"
src="${NOTO_DIR:-/usr/share/fonts/noto}"
unicodes="U+0020-007E,U+00A0-017F,U+2010-2027,U+2030-203A,U+20AC,U+2122,U+2190-2194,U+21BB,U+2212,U+00B0"
for w in Medium Bold; do
  uvx --from fonttools pyftsubset "$src/NotoSans-$w.ttf" --unicodes="$unicodes" \
    --layout-features='kern' --output-file="$out/NotoSans-$w.ttf"
done
sha256sum "$out"/NotoSans-Medium.ttf "$out"/NotoSans-Bold.ttf
