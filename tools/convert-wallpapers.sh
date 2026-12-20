#!/bin/bash
# Host-side only: make Revive sleep-screen wallpapers. Every PNG/JPEG under SRC (its
# subfolders too) becomes a 600x800 8-bit grey PNG in OUT, filled and centre-cropped,
# dithered to the panel's 16 greys, named <subfolder>-<name>.png in [a-z0-9-].
# SRC defaults to companion/wallpapers (gitignored), e.g. copied from the Kindle with
#   scp -r root@<kindle-ip>:/mnt/us/KindleCompanion/wallpapers companion/
# Usage: tools/convert-wallpapers.sh [SRC] [OUT]
# Then:  tools/deploy.sh <kindle-ip> --wallpapers OUT
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SRC="${1:-$HERE/../companion/wallpapers}"
OUT="${2:-$HERE/../revive/target/wallpapers}"
[ -d "$SRC" ] || { echo "no folder $SRC (usage: convert-wallpapers.sh [SRC] [OUT])" >&2; exit 2; }
command -v magick >/dev/null || { echo "needs ImageMagick 7 (magick)" >&2; exit 2; }
mkdir -p "$OUT"

n=0
while IFS= read -r -d '' f; do
  rel="${f#"$SRC"/}"
  name="$(printf '%s' "${rel%.*}" | tr '[:upper:]' '[:lower:]' | tr -c 'a-z0-9' '-' | tr -s '-')"
  name="${name#-}"; name="${name%-}"
  # The 16-grey palette (0, 17, ... 255) the panel shows; covers are dithered to it too.
  magick -quiet -size 1x16 gradient:black-white -write mpr:greys +delete \
    "$f" -auto-orient -resize '600x800^' -gravity center -extent 600x800 -colorspace Gray \
    -dither FloydSteinberg -remap mpr:greys \
    -strip -define png:color-type=0 -define png:bit-depth=8 "$OUT/$name.png"
  n=$((n + 1))
done < <(find "$SRC" -type f \( -iname '*.png' -o -iname '*.jpg' -o -iname '*.jpeg' \) -print0 | sort -z)
echo "converted $n wallpapers into $OUT"
