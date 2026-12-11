#!/bin/bash
# Disable Revive v2: the next boot starts the Amazon UI. Leaves binaries, settings and apps in place.
# Usage: tools/disable-revive.sh <kindle-ip> [--dry-run]
set -eu

USAGE="usage: disable-revive.sh <kindle-ip> [--dry-run]"
IP="${1:?$USAGE}"
case "$IP" in -*) echo "$USAGE" >&2; exit 2 ;; esac
DRY=0
case "${2:-}" in
  "") ;;
  --dry-run) DRY=1 ;;
  *) echo "$USAGE" >&2; exit 2 ;;
esac
[ "$#" -le 2 ] || { echo "$USAGE" >&2; exit 2; }
CMD='rm -f /var/local/revive/ENABLED /mnt/us/DONT_START_FRAMEWORK'

if [ "$DRY" = 1 ]; then
  echo "[dry-run] ssh root@$IP: $CMD"
  exit 0
fi

ssh -o ConnectTimeout=10 -i "$HOME/.ssh/kindle_k4_ed25519" -o IdentitiesOnly=yes "root@$IP" "$CMD"
echo "Revive disabled on $IP (removed ENABLED and DONT_START_FRAMEWORK)."
echo "The next boot uses the Amazon UI. Nothing was stopped or rebooted; Revive files remain."
echo "To re-enable: tools/enable-revive.sh $IP"
