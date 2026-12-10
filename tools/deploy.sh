#!/bin/bash
# Build Revive v2 for the Kindle 4 (armv7 musl) and install it under /mnt/us/revive/bin.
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

# First run only: preserve the v1 binaries.
# Atomic: build in bin-v1.tmp, then mv, so a partial copy never counts as a backup.
$SSH 'if [ ! -d /mnt/us/revive/bin-v1 ]; then rm -rf /mnt/us/revive/bin-v1.tmp && mkdir /mnt/us/revive/bin-v1.tmp && cp /mnt/us/revive/bin/home /mnt/us/revive/bin/revive-session /mnt/us/revive/bin-v1.tmp/ && mv /mnt/us/revive/bin-v1.tmp /mnt/us/revive/bin-v1; fi'

for b in $BINS; do
  # Temp name then mv, so a running binary is never overwritten in place.
  $SSH "cat > $DEST/$b.new" < "$OUT/$b"
  $SSH "chmod +x $DEST/$b.new && mv $DEST/$b.new $DEST/$b"
  echo "deployed $b"
done
