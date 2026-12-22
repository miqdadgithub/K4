#!/bin/sh
# Switches the parts of the Kindle's own system that Revive does not need. revive-session and
# Settings call it. A restart undoes all of it but the boot picture, which revive-boot takes
# back. Prints nothing when it worked, else the reason in words for the screen.
#   start on|off   when Revive starts; on|off is the setting "Remote access"
#   stock          before Amazon's screen starts
#   remote on|off  the setting was changed
ROOT="${REVIVE_ROOT:-}"
US="$ROOT/mnt/us"
VAR="$ROOT/var/local"
USBNET="$US/usbnet"
PID="$ROOT/var/run/revive-ssh.pid"
[ -n "$ROOT" ] || PATH="$PATH:/sbin:/usr/sbin:/bin:/usr/bin"

# Web reader, browser, "Phone-Home Daemon" and downloads: 26 MB, and only Amazon's screen uses them.
amazon() {
    for s in phd tmd webreaderd browserd; do
        [ -x "$ROOT/etc/init.d/$s" ] && "$ROOT/etc/init.d/$s" "$1" > /dev/null 2>&1
    done
}

# Ours and USBNetwork's, which also takes passwords. Open connections stay.
ssh_off() {
    for f in "$PID" "$USBNET/run/sshd.pid"; do
        [ -f "$f" ] || continue
        p=$(cat "$f")
        grep -q dropbear "$ROOT/proc/$p/cmdline" 2> /dev/null && kill "$p"
        rm -f "$f"
    done
    for i in 1 2 3; do
        iptables -D INPUT -i wlan0 -p tcp --dport 22 -j ACCEPT 2> /dev/null || break
    done
}

# Only with a key, never a password, and with an identity made on this Kindle: the one that
# comes with USBNetwork is the same for everybody.
ssh_on() {
    ssh="$USBNET/bin/dropbearmulti"
    host="$VAR/revive/ssh_host_key"
    [ -x "$ssh" ] || { echo "Remote access needs the USBNetwork add-on"; return; }
    grep -q '^ssh-' "$USBNET/etc/authorized_keys" 2> /dev/null || { echo "Put your key in usbnet/etc/authorized_keys first"; return; }
    ssh_off
    [ -s "$host" ] || "$ssh" dropbearkey -t ed25519 -f "$host" > /dev/null 2>&1
    if "$ssh" dropbear -s -K 15 -P "$PID" -r "$host" > /dev/null 2>&1; then
        iptables -I INPUT -i wlan0 -p tcp --dport 22 -j ACCEPT
    else
        echo "Remote access could not start"
    fi
}

# Amazon draws reboot.png when the Kindle goes down for a restart, which stays on the screen
# until its start-up draws splash.png. Both come from the folder behind this link. The link gets
# a folder of ours, in which every other picture is still Amazon's own file.
boot_picture() {
    link="$VAR/eink/images"
    ours="$VAR/revive/screens"
    picture="$US/revive/screens/splash.png"
    [ -f "$picture" ] && [ -L "$link" ] || return
    if [ ! -e "$link/.revive" ]; then
        rm -rf "$ours"
        mkdir -p "$ours" || return
        for f in "$link"/*; do
            ln -s "$link.amazon/${f##*/}" "$ours/${f##*/}"
        done
    fi
    for f in splash.png reboot.png; do
        cmp -s "$picture" "$ours/$f" && continue
        # mv replaces a link to Amazon's file; cp alone would write into that file.
        cp "$picture" "$ours/new" && mv -f "$ours/new" "$ours/$f" || return
    done
    [ -e "$link/.revive" ] && return
    touch "$ours/.revive" || return
    rm -f "$link.amazon"
    mv "$link" "$link.amazon" && ln -s "$ours" "$link"
}

# An update replaces programs that are running; the drive keeps the old ones under these names.
old_programs() { rm -f "$US/revive/bin"/.fuse_hidden*; }

case "$1 $2" in
    "start on") old_programs; boot_picture; ssh_on; amazon stop ;;
    "start off") old_programs; boot_picture; ssh_off; amazon stop ;;
    "stock ") amazon start ;;
    "remote on") ssh_on ;;
    "remote off") ssh_off ;;
    *) echo "usage: system.sh start on|off, stock, remote on|off"; exit 2 ;;
esac
exit 0
