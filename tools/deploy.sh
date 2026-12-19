#!/bin/bash
# Build Revive v2 for the Kindle 4 (armv7 musl) and install it under /mnt/us/revive/bin;
# without --bin, also update the Kindle Companion KOReader plugin when KOReader is there.
# Usage: tools/deploy.sh <kindle-ip> [--bin NAME]     (NAME: home | revive-session)
set -eu

IP="${1:?usage: deploy.sh <kindle-ip> [--bin NAME]}"; shift
BINS="home revive-session"
if [ "${1:-}" = "--bin" ]; then BINS="${2:?--bin needs a name}"; fi

HERE="$(cd "$(dirname "$0")" && pwd)"
TARGET=armv7-unknown-linux-musleabihf
OUT="$HERE/../revive/target/$TARGET/release"
SSH="ssh -i $HOME/.ssh/kindle_k4_ed25519 -o IdentitiesOnly=yes root@$IP"
DEST=/mnt/us/revive/bin

(cd "$HERE/../revive" && cargo build --release --target "$TARGET")

# Keep Wi-Fi up while developing.
$SSH 'lipc-set-prop com.lab126.powerd preventScreenSaver 1' || true

$SSH "mkdir -p $DEST"

# First run only: preserve the v1 binaries, those that exist (none on a fresh device).
# Atomic: build in bin-v1.tmp, then mv, so a partial copy never counts as a backup.
$SSH 'cd /mnt/us/revive && if [ ! -d bin-v1 ]; then
  have=""
  for f in home revive-session; do [ -f bin/$f ] && have="$have bin/$f"; done
  if [ -n "$have" ]; then
    rm -rf bin-v1.tmp && mkdir bin-v1.tmp && cp $have bin-v1.tmp/ && mv bin-v1.tmp bin-v1
  fi
fi'

for b in $BINS; do
  # Temp name then mv, so a running binary is never overwritten in place.
  $SSH "cat > $DEST/$b.new" < "$OUT/$b"
  $SSH "chmod +x $DEST/$b.new && mv $DEST/$b.new $DEST/$b"
  echo "deployed $b"
done

# The plugin returns to Revive when a book opened from Revive is closed. Same temp-then-mv.
PLUGIN_SRC="$HERE/../koreader/plugins/kindlecompanion.koplugin"
PLUGIN=/mnt/us/koreader/plugins/kindlecompanion.koplugin
if [ "$BINS" = "home revive-session" ] && $SSH "[ -d /mnt/us/koreader/plugins ]"; then
  $SSH "mkdir -p $PLUGIN"
  for f in main.lua _meta.lua; do
    $SSH "cat > $PLUGIN/$f.new" < "$PLUGIN_SRC/$f"
    $SSH "mv $PLUGIN/$f.new $PLUGIN/$f"
  done
  echo "deployed kindlecompanion.koplugin"
fi
