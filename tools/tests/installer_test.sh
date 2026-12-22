#!/bin/sh
# Runs the installer against a pretend Kindle: `busybox sh tools/tests/installer_test.sh` (or
# any sh), from anywhere. SH is the shell the installer itself runs in.
set -u
HERE="$(cd "$(dirname "$0")/../.." && pwd)"
SH="${SH:-sh}"
K="$(mktemp -d)"
trap 'rm -rf "$K"' 0
export REVIVE_ROOT="$K"
FAILED=0

check() {
    if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; FAILED=1; fi
}
run() { $SH "$K/mnt/us/extensions/revive/revive.sh" ${1:-} > "$K/out" 2>&1; }

# The system partition is only writable between `mntroot rw` and `mntroot ro`.
mkdir -p "$K/tools" "$K/etc/init.d" "$K/etc/rc5.d" "$K/mnt/us/koreader/plugins" "$K/mnt/us/revive/install" "$K/mnt/us/revive/bin" "$K/mnt/us/revive/data" "$K/var/local"
printf '#!/bin/sh\necho "$1" >> "%s/mounts"\n' "$K" > "$K/tools/mntroot"
chmod +x "$K/tools/mntroot"
PATH="$K/tools:$PATH"
cp -r "$HERE/installer/extensions" "$K/mnt/us/"
cp "$HERE"/rootfs/etc/init.d/* "$HERE/revive/plugins/koreader/app.toml" "$HERE"/koreader/plugins/kindlecompanion.koplugin/*.lua "$K/mnt/us/revive/install/"
echo program > "$K/mnt/us/revive/bin/home"
echo program > "$K/mnt/us/revive/bin/revive-session"
echo mine > "$K/mnt/us/revive/data/calendar.ics"
(cd "$K/mnt/us/revive" && find bin install -type f ! -name md5 | while read -r f; do echo "$(md5sum < "$f" | cut -d' ' -f1) $f"; done > "$K/md5")
mv "$K/md5" "$K/mnt/us/revive/install/md5"
FLAG="$K/var/local/revive/ENABLED"
nothing_in_etc='[ -z "$(find "$K/etc" -name "*revive*")" ]'

echo "Kindle 5.6.1.1" > "$K/etc/prettyversion.txt"
run install
check "another Kindle is refused" "[ $? = 1 ] && $nothing_in_etc && [ ! -e '$K/mounts' ]"

echo "Kindle 4.1.4 (3543630009)" > "$K/etc/prettyversion.txt"
echo half > "$K/mnt/us/revive/bin/home"
run install
check "a damaged file is refused" "[ $? = 1 ] && grep -q 'bin/home is damaged' '$K/out' && $nothing_in_etc && [ ! -e '$FLAG' ]"

echo program > "$K/mnt/us/revive/bin/home"
run on
check "switching on needs an installation" "[ $? = 1 ] && [ ! -e '$FLAG' ]"

run install
check "installs" "[ $? = 0 ] && [ -e '$FLAG' ] && grep -q 'Revive is installed' '$K/out'"
check "start-up scripts run in the right places" \
    "cmp -s '$K/etc/rc5.d/S94revive-boot' '$HERE/rootfs/etc/init.d/revive-boot' && cmp -s '$K/etc/rc5.d/S97revive-session' '$HERE/rootfs/etc/init.d/revive-session' && [ -x '$K/etc/init.d/revive-boot' ]"
check "the KOReader parts arrive" "[ -f '$K/mnt/us/revive/apps/koreader/app.toml' ] && [ -f '$K/mnt/us/koreader/plugins/kindlecompanion.koplugin/main.lua' ]"
check "the system partition is read-only again" "[ \"\$(tail -1 '$K/mounts')\" = ro ]"
run install
check "again, as an update" "[ $? = 0 ] && [ -e '$K/etc/rc5.d/S94revive-boot' ]"

touch "$K/mnt/us/DONT_START_FRAMEWORK"
run off
check "switches off" "[ $? = 0 ] && [ ! -e '$FLAG' ] && [ ! -e '$K/mnt/us/DONT_START_FRAMEWORK' ]"
run on
check "switches on" "[ $? = 0 ] && [ -e '$FLAG' ]"

run remove
check "removes everything but the owner's data" \
    "[ $? = 0 ] && $nothing_in_etc && [ ! -e '$FLAG' ] && [ ! -e '$K/mnt/us/koreader/plugins/kindlecompanion.koplugin' ] && [ \"\$(cat '$K/mnt/us/revive/data/calendar.ics')\" = mine ]"
check "and leaves the partition read-only" "[ \"\$(tail -1 '$K/mounts')\" = ro ]"
run
check "no word: says how to use it" "[ $? = 2 ]"
exit $FAILED
