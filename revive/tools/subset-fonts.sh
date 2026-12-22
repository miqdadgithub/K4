#!/bin/sh
# Rebuilds the embedded fonts: Noto Sans Medium and Bold cut to Latin plus the marks the UI uses,
# and Noto Sans Arabic Medium and Bold cut to the ready-joined letter forms (see src/rtl.rs).
# Source: Arch package noto-fonts (/usr/share/fonts/noto). Needs uv (uvx) for fonttools.
set -eu
out="$(cd "$(dirname "$0")/../crates/ink-ui/fonts" && pwd)"
src="${NOTO_DIR:-/usr/share/fonts/noto}"
unicodes="U+0020-007E,U+00A0-017F,U+2010-2027,U+2030-203A,U+20AC,U+2122,U+2190-2194,U+21BB,U+2212,U+00B0"
arabic="U+060C,U+061B,U+061F,U+0640,U+0660-066C,U+06F0-06F9,U+FB56-FB59,U+FB7A-FB7D,U+FB8A-FB8B,U+FB8E-FB95,U+FBFC-FBFF,U+FE80-FEFC"
for w in Medium Bold; do
  uvx --from fonttools pyftsubset "$src/NotoSans-$w.ttf" --unicodes="$unicodes" \
    --layout-features='kern' --output-file="$out/NotoSans-$w.ttf"
  uvx --from fonttools pyftsubset "$src/NotoSansArabic-$w.ttf" --unicodes="$arabic" \
    --layout-features='' --no-hinting --output-file="$out/NotoSansArabic-$w.ttf"
done
sha256sum "$out"/*.ttf
