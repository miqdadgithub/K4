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
sys() { $SH "$K/mnt/us/revive/bin/system.sh" "$@" > "$K/out" 2>&1; }
run() { $SH "$K/mnt/us/extensions/revive/revive.sh" ${1:-} > "$K/out" 2>&1; }

# The system partition is only writable between `mntroot rw` and `mntroot ro`.
mkdir -p "$K/tools" "$K/etc/init.d" "$K/etc/rc5.d" "$K/mnt/us/koreader/plugins" "$K/mnt/us/revive/install" "$K/mnt/us/revive/bin" "$K/mnt/us/revive/data" "$K/var/local"
printf '#!/bin/sh\necho "$1" >> "%s/mounts"\n' "$K" > "$K/tools/mntroot"
chmod +x "$K/tools/mntroot"
PATH="$K/tools:$PATH"
cp -r "$HERE/installer/extensions" "$K/mnt/us/"
cp "$HERE"/rootfs/etc/init.d/* "$HERE/revive/plugins/koreader/app.toml" "$HERE"/koreader/plugins/kindlecompanion.koplugin/*.lua "$K/mnt/us/revive/install/"
cp -r "$HERE/blueprints" "$K/mnt/us/revive/install/"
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
    "cmp -s '$K/etc/rc5.d/S01revive-boot' '$HERE/rootfs/etc/init.d/revive-boot' && cmp -s '$K/etc/rc5.d/S94revive-boot' '$HERE/rootfs/etc/init.d/revive-boot' && cmp -s '$K/etc/rc5.d/S97revive-session' '$HERE/rootfs/etc/init.d/revive-session' && [ -x '$K/etc/init.d/revive-boot' ]"
check "the KOReader parts arrive" "[ -f '$K/mnt/us/revive/apps/koreader/app.toml' ] && [ -f '$K/mnt/us/koreader/plugins/kindlecompanion.koplugin/main.lua' ]"
check "the system partition is read-only again" "[ \"\$(tail -1 '$K/mounts')\" = ro ]"
check "sample blueprints arrive" "[ -f '$K/mnt/us/documents/Blueprints/Bird house.md' ]"
rm "$K/mnt/us/documents/Blueprints/"*; echo mine > "$K/mnt/us/documents/Blueprints/plan.md"
run install
check "again, as an update" "[ $? = 0 ] && [ -e '$K/etc/rc5.d/S94revive-boot' ]"
check "the owner's blueprints are left alone" "[ \"\$(ls '$K/mnt/us/documents/Blueprints')\" = plan.md ]"

# Amazon's own parts: programs, the boot picture and USBNetwork's SSH.
mkdir -p "$K/opt/screens" "$K/var/local/eink" "$K/var/run" "$K/proc/11" "$K/proc/22" "$K/mnt/us/revive/screens" "$K/mnt/us/usbnet/bin" "$K/mnt/us/usbnet/etc" "$K/mnt/us/usbnet/run"
for s in phd browserd; do printf '#!/bin/sh\necho "%s $1" >> "%s/services"\n' "$s" "$K" > "$K/etc/init.d/$s"; chmod +x "$K/etc/init.d/$s"; done
echo amazon > "$K/opt/screens/splash.png"; echo reboot > "$K/opt/screens/reboot.png"; echo battery > "$K/opt/screens/critbatt.png"
ln -s "$K/opt/screens" "$K/var/local/eink/images"
echo revive > "$K/mnt/us/revive/screens/splash.png"
cp "$HERE/installer/system.sh" "$K/mnt/us/revive/bin/"
# iptables: one rule to delete, then none. dropbear: writes its pid file. kill is the shell's own.
cat > "$K/tools/iptables" <<STUB
#!/bin/sh
echo "\$1" >> "$K/firewall"
[ "\$1" = -I ] || { [ -e "$K/rule" ] && rm "$K/rule"; }
STUB
cat > "$K/mnt/us/usbnet/bin/dropbearmulti" <<STUB
#!/bin/sh
echo "\$*" >> "$K/ssh"
[ "\$1" = dropbearkey ] && echo key > "\$5"
[ "\$1" = dropbear ] && echo 22 > "\$6"
exit 0
STUB
chmod +x "$K/tools/iptables" "$K/mnt/us/usbnet/bin/dropbearmulti"
IMAGES="$K/var/local/eink/images"
AMAZON="[ \"\$(cat '$K/opt/screens/splash.png' '$K/opt/screens/reboot.png' '$IMAGES/critbatt.png' | tr '\n' ' ')\" = 'amazon reboot battery ' ]"
pictures() { echo "[ \"\$(cat '$IMAGES/splash.png' '$IMAGES/reboot.png' | tr '\n' ' ')\" = '$1 $1 ' ] && $AMAZON"; }

echo 11 > "$K/mnt/us/usbnet/run/sshd.pid"; touch "$K/rule" "$K/mnt/us/revive/bin/.fuse_hidden0001"
sys start off
check "start: Amazon's programs stop, silently" "[ $? = 0 ] && [ ! -s '$K/out' ] && [ \"\$(cat '$K/services')\" = 'phd stop
browserd stop' ]"
check "start: USBNetwork's SSH and its firewall hole are closed" "[ ! -e '$K/mnt/us/usbnet/run/sshd.pid' ] && [ ! -e '$K/rule' ] && [ ! -e '$K/ssh' ]"
check "start: our picture at the start and at a restart, Amazon's others and files stay" "$(pictures revive)"
echo mine > "$K/mnt/us/revive/screens/splash.png"
sys start off
check "a changed boot picture is taken over" "$(pictures mine)"
rm "$IMAGES/reboot.png"; ln -s "$IMAGES.amazon/reboot.png" "$IMAGES/reboot.png"
sys start off
check "an earlier version's folder gets our restart picture, Amazon's file stays" "$(pictures mine)"

sys remote on
check "remote access without a key says so" "grep -q 'Put your key' '$K/out' && [ ! -e '$K/ssh' ]"
echo "ssh-ed25519 AAAA me" > "$K/mnt/us/usbnet/etc/authorized_keys"
sys remote on
check "remote access takes keys only, with its own identity" "[ ! -s '$K/out' ] && grep -q '^dropbear -s .*revive/ssh_host_key' '$K/ssh' && [ -s '$K/var/local/revive/ssh_host_key' ] && [ \"\$(tail -1 '$K/firewall')\" = -I ]"
check "start: old program copies are gone, the programs stay" "[ ! -e '$K/mnt/us/revive/bin/.fuse_hidden0001' ] && [ -e '$K/mnt/us/revive/bin/home' ]"
sys start on
check "the identity stays the same" "[ \"\$(grep -c dropbearkey '$K/ssh')\" = 1 ]"
check "its process number is kept" "[ -s '$K/var/run/revive-ssh.pid' ]"
sys remote off
check "remote access goes off" "[ ! -e '$K/var/run/revive-ssh.pid' ] && [ \"\$(tail -1 '$K/firewall')\" = -D ]"
sys stock
check "Amazon's programs come back for Amazon's screen" "[ \"\$(tail -1 '$K/services')\" = 'browserd start' ]"

# The start itself. eips draws, mount hides it: both say what they did in one list.
mkdir -p "$K/usr/sbin" "$K/tmp"
printf '#!/bin/sh\nfor f; do :; done; echo "draws $(cat "$f")" >> "%s/drawn"\n' "$K" > "$K/usr/sbin/eips"
printf '#!/bin/sh\necho hidden >> "%s/drawn"; echo "$3 $4 none rw 0 0" >> "%s/proc/mounts"\n' "$K" "$K" > "$K/tools/mount"
printf '#!/bin/sh\necho visible >> "%s/drawn"; : > "%s/proc/mounts"\n' "$K" "$K" > "$K/tools/umount"
chmod +x "$K/usr/sbin/eips" "$K/tools/mount" "$K/tools/umount"
drawn() { [ "$(tr '\n' ' ' < "$K/drawn")" = "$1" ]; }
program() { printf '#!/bin/sh\nexit %s\n' "$1" > "$K/mnt/us/revive/bin/revive-session"; chmod +x "$K/mnt/us/revive/bin/revive-session"; }
: > "$K/drawn"; : > "$K/proc/mounts"; program 0
$SH "$K/etc/rc5.d/S01revive-boot" start; $SH "$K/etc/rc5.d/S94revive-boot" start
check "a start draws our picture, then nobody else draws" "drawn 'draws mine draws mine hidden ' && [ -e '$K/mnt/us/DONT_START_FRAMEWORK' ]"
$SH "$K/etc/init.d/revive-boot" show-screen; $SH "$K/etc/init.d/revive-boot" show-screen
check "until Revive runs" "drawn 'draws mine draws mine hidden visible '"

: > "$K/drawn"; program 1
$SH "$K/etc/rc5.d/S01revive-boot" start; $SH "$K/etc/rc5.d/S94revive-boot" start
check "a start with Amazon's screen gets Amazon's picture back" "drawn 'draws mine draws amazon ' && [ \"\$(cat '$IMAGES/splash.png')\" = amazon ] && [ ! -e '$K/var/local/eink/images.amazon' ] && [ ! -e '$K/mnt/us/DONT_START_FRAMEWORK' ]"
: > "$K/drawn"; rm "$FLAG"
$SH "$K/etc/rc5.d/S01revive-boot" start; $SH "$K/etc/rc5.d/S94revive-boot" start
check "switched off, the start is all Amazon's" "[ ! -s '$K/drawn' ]"
touch "$FLAG"
sys start off
echo program > "$K/mnt/us/revive/bin/revive-session"

# The picture before any script runs. Amazon's tool replaces it with those of a folder, and
# like here it removes the link to the pictures first and makes a new one to the folder.
MARK="$K/var/local/revive/kernel-picture"; AMAZONS="$K/opt/amazon/low_level_screens/600x800"
mkdir -p "$K/usr/bin" "${AMAZONS%/*}"; ln -s "$K/opt/screens" "$AMAZONS"
tool() {
    cat > "$K/usr/bin/install_boot_images" <<STUB
#!/bin/sh
rm -rf "$IMAGES"
cat "\$1/splash.png" >> "$K/kernel" || echo nothing >> "$K/kernel"
ln -s "\$1" "$IMAGES"
exit $1
STUB
    chmod +x "$K/usr/bin/install_boot_images"
}
kernel() { [ "$(tr '\n' ' ' < "$K/kernel")" = "$1" ]; }
rm "$IMAGES/.revive"; tool 0; : > "$K/kernel"
run first-picture
check "the first picture waits until Revive has made its own" "[ $? = 1 ] && kernel '' && [ ! -e '$MARK' ]"
touch "$IMAGES/.revive"; tool 1
run first-picture
check "a failed first picture is Amazon's again, and says so" "[ $? = 1 ] && kernel 'mine amazon ' && [ ! -e '$MARK' ]"
tool 0; : > "$K/kernel"; sys start off
run first-picture
check "the first picture is ours, the others stay" "[ $? = 0 ] && kernel 'mine ' && [ -e '$MARK' ] && $(pictures mine)"
: > "$K/drawn"; program 0
$SH "$K/etc/rc5.d/S01revive-boot" start
check "then the start does not draw it a second time" "[ ! -s '$K/drawn' ]"

touch "$K/mnt/us/DONT_START_FRAMEWORK"
run off
check "switching off gives the kernel Amazon's picture back" "kernel 'mine amazon ' && [ ! -e '$MARK' ]"
check "switches off" "grep -q 'Revive is off' '$K/out' && [ \"\$(cat '$IMAGES/splash.png')\" = amazon ] && [ ! -e '$FLAG' ] && [ ! -e '$K/mnt/us/DONT_START_FRAMEWORK' ]"
run on
check "switches on" "[ $? = 0 ] && [ -e '$FLAG' ]"

sys start off
run remove
check "removes everything but the owner's data" \
    "[ $? = 0 ] && $nothing_in_etc && [ ! -e '$FLAG' ] && [ ! -e '$K/mnt/us/koreader/plugins/kindlecompanion.koplugin' ] && [ \"\$(cat '$K/mnt/us/revive/data/calendar.ics')\" = mine ]"
check "and leaves the partition read-only" "[ \"\$(tail -1 '$K/mounts')\" = ro ]"
run
check "no word: says how to use it" "[ $? = 2 ]"
exit $FAILED
