#!/bin/sh
# Installs, switches and removes Revive, on the Kindle 4 itself: from the KUAL menu or over
# SSH (`sh /mnt/us/extensions/revive/revive.sh install`).
#
# On the system partition it only adds two start-up scripts and their links; `remove` takes
# them away again. No Amazon file there is changed. The boot picture is a link in the writable
# part of the Kindle (see system.sh).
#
# `first-picture` is extra, nothing else calls it: the kernel shows a picture for 12 seconds
# before any script runs. It comes from a small area that also holds the display's calibration.
# Amazon's own tool fills that area from a folder; `off` and `remove` put Amazon's back.

# Tests point this at a pretend Kindle.
ROOT="${REVIVE_ROOT:-}"
US="$ROOT/mnt/us"
REVIVE="$US/revive"
FROM="$REVIVE/install"
FLAG="$ROOT/var/local/revive/ENABLED"
SKIP_AMAZON="$US/DONT_START_FRAMEWORK"
ETC="$ROOT/etc"
# Not the link to it: the tool removes that first.
OURS="$ROOT/var/local/revive/screens"
AMAZONS="$ROOT/opt/amazon/low_level_screens/600x800"
# A copy of the picture the kernel has from us.
KERNEL_HAS="$ROOT/var/local/revive/kernel-picture"
# Over SSH the search path has no /usr/sbin, where mntroot is.
[ -n "$ROOT" ] || PATH="$PATH:/usr/sbin:/sbin"

say() {
    echo "$1"
    mkdir -p "$REVIVE/logs" && echo "$(date) $1" >> "$REVIVE/logs/install.log"
    # Amazon's own tool for text on the screen; the last lines are free under KUAL.
    if [ -z "$ROOT" ] && [ -x /usr/sbin/eips ]; then
        /usr/sbin/eips 1 "${LINE:-36}" "$1                              " > /dev/null 2>&1
        LINE=$((${LINE:-36} + 1))
    fi
}

fail() {
    say "Revive: $1"
    exit 1
}

# Every file that arrived must be whole: a drive unplugged too early leaves half files.
check_files() {
    [ -f "$FROM/md5" ] || fail "revive/install is missing. Copy it again."
    while read -r sum name; do
        have=$(md5sum "$REVIVE/$name" 2> /dev/null)
        [ "${have%% *}" = "$sum" ] || fail "revive/$name is damaged. Copy it again."
    done < "$FROM/md5" || exit 1
}

root_rw() {
    mntroot rw > /dev/null 2>&1 || fail "cannot write to the system partition"
    trap 'mntroot ro > /dev/null 2>&1' 0
}

# Copy next to the target, compare, then rename: never half a start-up script.
put() {
    cp "$1" "$2.new" && chmod 755 "$2.new" && cmp -s "$1" "$2.new" && mv "$2.new" "$2" && return 0
    rm -f "$2.new"
    fail "cannot write $2"
}

switch_on() {
    mkdir -p "${FLAG%/*}" && touch "$FLAG" || fail "cannot write $FLAG"
}

kernel_picture() { "$ROOT/usr/bin/install_boot_images" "$1" > /dev/null 2>&1; }

# First of all when removing: from here on every start is Amazon's.
switch_off() {
    rm -f "$FLAG" "$SKIP_AMAZON"
    [ -x "$ETC/init.d/revive-boot" ] && "$ETC/init.d/revive-boot" amazon-picture
    [ ! -e "$FLAG" ] || fail "cannot remove $FLAG"
    [ -e "$KERNEL_HAS" ] || return 0
    if kernel_picture "$AMAZONS"; then rm -f "$KERNEL_HAS"; else say "Amazon's first picture could not be put back."; fi
}

[ "$(id -u)" = 0 ] || [ -n "$ROOT" ] || fail "needs root"

case "$1" in
    install)
        # Another Kindle's start-up is different; adding to it could stop it from starting.
        grep -q 'Kindle 4\.' "$ETC/prettyversion.txt" 2> /dev/null || fail "only for the Kindle 4 (no touch)"
        check_files
        root_rw
        put "$FROM/revive-boot" "$ETC/init.d/revive-boot"
        put "$FROM/revive-session" "$ETC/init.d/revive-session"
        for n in S01 S94; do
            ln -sf ../init.d/revive-boot "$ETC/rc5.d/${n}revive-boot" || fail "cannot link revive-boot"
        done
        ln -sf ../init.d/revive-session "$ETC/rc5.d/S97revive-session" || fail "cannot link revive-session"
        mkdir -p "$REVIVE/apps/koreader" && cp "$FROM/app.toml" "$REVIVE/apps/koreader/app.toml"
        if [ -d "$US/koreader/plugins" ]; then
            PLUGIN="$US/koreader/plugins/kindlecompanion.koplugin"
            mkdir -p "$PLUGIN" && cp "$FROM"/*.lua "$PLUGIN/"
        else
            say "KOReader is not installed: books need it."
        fi
        # Samples, unless the owner has blueprints already.
        [ -e "$US/documents/Blueprints" ] || { mkdir -p "$US/documents" && cp -r "$FROM/blueprints" "$US/documents/Blueprints"; }
        switch_on
        say "Revive is installed. Restart the Kindle."
        say "Hold Back while it starts to get Amazon's screen."
        ;;
    on)
        [ -e "$ETC/rc5.d/S94revive-boot" ] || fail "not installed yet"
        switch_on
        say "Revive is on from the next restart."
        ;;
    first-picture)
        [ -e "$OURS/.revive" ] || fail "restart into Revive once, then try again"
        if ! kernel_picture "$OURS"; then
            kernel_picture "$AMAZONS"
            fail "the first picture could not be replaced"
        fi
        cp "$OURS/splash.png" "$KERNEL_HAS"
        say "The Kindle starts with Revive's picture now."
        ;;
    off)
        switch_off
        say "Revive is off from the next restart."
        ;;
    remove)
        switch_off
        root_rw
        rm -f "$ETC/rc5.d/S01revive-boot" "$ETC/rc5.d/S94revive-boot" "$ETC/rc5.d/S97revive-session" "$ETC/init.d/revive-boot" "$ETC/init.d/revive-session"
        rm -rf "$US/koreader/plugins/kindlecompanion.koplugin"
        say "Revive is removed. Restart the Kindle."
        say "Your calendar and tasks stay in the folder revive."
        ;;
    *)
        echo "usage: revive.sh install | on | first-picture | off | remove" >&2
        exit 2
        ;;
esac
