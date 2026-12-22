#!/bin/sh
# Rebuilds the embedded fonts, cut down to the letters Revive shows (see crates/ink-ui/fonts/SOURCES.txt).
# NOTO_DIR: the noto-fonts package's folder. PIXEL_DIR: GeistPixel-Square.woff2 (npm package geist 1.10.0)
# and DepartureMono-Regular.otf (release v1.500). Needs uv (uvx) for fonttools.
set -eu
out="$(cd "$(dirname "$0")/../crates/ink-ui/fonts" && pwd)"
noto="${NOTO_DIR:-/usr/share/fonts/noto}"
latin="U+0020-007E,U+00A0-017F,U+0218-021B,U+2010-2027,U+2030-203A,U+20AC,U+2122,U+2190-2194,U+21BB,U+2212,U+00B0,U+1E9E"
drawing="U+2500-25FF,U+2713-2717"
arabic="U+060C,U+061B,U+061F,U+0640,U+0660-066C,U+06F0-06F9,U+FB56-FB59,U+FB7A-FB7D,U+FB8A-FB8B,U+FB8E-FB95,U+FBFC-FBFF,U+FE80-FEFC"
# cut <font> <name> <unicodes>
cut() {
  uvx --from fonttools --with brotli pyftsubset "$1" --unicodes="$3" --layout-features='' --no-hinting --output-file="$out/$2.ttf"
}
for w in Medium Bold; do
  cut "$noto/NotoSans-$w.ttf" "NotoSans-$w" "$latin"
  cut "$noto/NotoSerif-$w.ttf" "NotoSerif-$w" "$latin"
  cut "$noto/NotoSansArabic-$w.ttf" "NotoSansArabic-$w" "$arabic"
done
cut "$noto/NotoSansMono-Medium.ttf" NotoSansMono-Medium "$latin,$drawing"
cut "$noto/NotoSansSymbols2-Regular.ttf" NotoSansSymbols2-Chess "U+2654-265F"
if [ -n "${PIXEL_DIR:-}" ]; then
  square="$(mktemp -d)/square.ttf"
  uvx --from fonttools --with brotli fonttools ttLib.woff2 decompress -o "$square" "$PIXEL_DIR/GeistPixel-Square.woff2"
  cut "$square" GeistPixel-Square "$latin"
  cut "$PIXEL_DIR/DepartureMono-Regular.otf" DepartureMono-Regular "$latin"
fi
sha256sum "$out"/*.ttf
