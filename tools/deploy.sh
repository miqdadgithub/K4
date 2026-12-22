#!/bin/bash
# Build Revive and install it on a Kindle over SSH: the same files and the same installer as
# the download (tools/package.sh, installer/extensions/revive/revive.sh). The Kindle needs
# Remote access on (Settings > Advanced) or USBNetwork.
# Usage: tools/deploy.sh <kindle-ip> [--bin NAME | --wallpapers DIR]
#   --bin NAME        only that program (home | revive-session)
#   --wallpapers DIR  only DIR's PNGs, from tools/convert-wallpapers.sh
set -eu

USAGE="usage: deploy.sh <kindle-ip> [--bin NAME | --wallpapers DIR]"
IP="${1:?$USAGE}"
case "$IP" in -*) echo "$USAGE" >&2; exit 2 ;; esac
HERE="$(cd "$(dirname "$0")/.." && pwd)"
kindle() { ssh -o ConnectTimeout=10 -i "$HOME/.ssh/kindle_k4_ed25519" -o IdentitiesOnly=yes "root@$IP" "$1"; }

# Copies the folders $2... of $1 into /mnt/us. First beside their place, then renamed one by
# one: a running program is never overwritten, a lost connection leaves no half files.
send() {
  tar -C "$1" -cf - "${@:2}" | kindle '
    N=/mnt/us/revive/new; rm -rf $N; mkdir -p $N && tar -xf - -C $N && cd $N || exit 1
    find . -type f | while read -r f; do mkdir -p "/mnt/us/${f%/*}" && mv "$f" "/mnt/us/$f" || exit 1; done || exit 1
    cd / && rm -rf $N'
}

case "${2:-}" in
  --wallpapers)
    STAGE="$(mktemp -d)"
    trap 'rm -rf "$STAGE"' EXIT
    mkdir -p "$STAGE/revive/wallpapers"
    cp "${3:?--wallpapers needs a folder}"/*.png "$STAGE/revive/wallpapers/"
    send "$STAGE" revive/wallpapers
    exit 0
    ;;
  --bin | "") ;;
  *) echo "$USAGE" >&2; exit 2 ;;
esac

"$HERE/tools/package.sh"
# No sleep while copying (Wi-Fi goes with it); allowed again whatever happens.
kindle 'lipc-set-prop com.lab126.powerd preventScreenSaver 1' || true
trap "kindle 'lipc-set-prop com.lab126.powerd preventScreenSaver 0' || true" EXIT
if [ "${2:-}" = --bin ]; then
  send "$HERE/revive/target/package/kindle" "revive/bin/${3:?--bin needs a name}"
else
  send "$HERE/revive/target/package/kindle" extensions revive
  kindle 'sh /mnt/us/extensions/revive/revive.sh install'
fi
