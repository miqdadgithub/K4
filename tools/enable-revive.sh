#!/bin/bash
# Enable Revive v2 as the Kindle 4 home screen (takes effect on next boot).
# Usage: tools/enable-revive.sh <kindle-ip> [--dry-run]
# --dry-run prints the remote commands instead of running them.
set -eu

USAGE="usage: enable-revive.sh <kindle-ip> [--dry-run]"
IP="${1:?$USAGE}"
case "$IP" in -*) echo "$USAGE" >&2; exit 2 ;; esac
DRY=0
case "${2:-}" in
  "") ;;
  --dry-run) DRY=1 ;;
  *) echo "$USAGE" >&2; exit 2 ;;
esac
[ "$#" -le 2 ] || { echo "$USAGE" >&2; exit 2; }

HERE="$(cd "$(dirname "$0")" && pwd)"
APP_TOML="$HERE/../revive/plugins/koreader/app.toml"
[ -f "$APP_TOML" ] || { echo "missing $APP_TOML" >&2; exit 1; }

# remote CMD: run CMD in the Kindle's sh (stdin is passed through).
remote() {
  if [ "$DRY" = 1 ]; then
    echo "[dry-run] ssh root@$IP: $1"
    # Drain stdin so pipelines behave the same.
    cat > /dev/null < /dev/null
  else
    ssh -o ConnectTimeout=10 -i "$HOME/.ssh/kindle_k4_ed25519" -o IdentitiesOnly=yes "root@$IP" "$1"
  fi
}

CHECK='ok=1
for f in /mnt/us/revive/bin/home /mnt/us/revive/bin/revive-session; do
  if [ ! -x "$f" ]; then echo "missing or not executable: $f" >&2; ok=0; fi
done
for f in /etc/init.d/revive-boot /etc/init.d/revive-session; do
  if [ ! -e "$f" ]; then echo "missing: $f" >&2; ok=0; fi
done
[ "$ok" = 1 ]'

if [ "$DRY" = 1 ]; then
  remote "$CHECK"
elif ! remote "$CHECK"; then
  echo "refusing to enable: Revive is not fully installed on the device (run tools/deploy.sh first)." >&2
  exit 1
fi

D=/mnt/us/revive/apps/koreader
remote "mkdir -p $D && rm -f $D/app.toml.new"
if [ "$DRY" = 1 ]; then
  remote "cat > $D/app.toml.new < $APP_TOML"
else
  ssh -o ConnectTimeout=10 -i "$HOME/.ssh/kindle_k4_ed25519" -o IdentitiesOnly=yes "root@$IP" "cat > $D/app.toml.new" < "$APP_TOML"
fi
remote "mv $D/app.toml.new $D/app.toml"

if [ "$DRY" = 1 ]; then
  remote 'if [ ! -e /mnt/us/koreader/koreader.sh ]; then echo "WARNING: /mnt/us/koreader/koreader.sh not found; the KOReader app will not launch"; fi'
elif ! ssh -o ConnectTimeout=10 -i "$HOME/.ssh/kindle_k4_ed25519" -o IdentitiesOnly=yes "root@$IP" '[ -e /mnt/us/koreader/koreader.sh ]'; then
  echo "WARNING: /mnt/us/koreader/koreader.sh not found; the KOReader app will not launch" >&2
fi

remote 'mkdir -p /var/local/revive && touch /var/local/revive/ENABLED'

cat <<MSG
Revive enabled on $IP:
  - checked binaries and init scripts
  - installed koreader app.toml
  - created /var/local/revive/ENABLED
Reboot to start Revive; hold Back while rebooting to get the Amazon UI for one boot.
To disable: tools/disable-revive.sh $IP
MSG
