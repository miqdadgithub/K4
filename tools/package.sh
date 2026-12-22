#!/bin/bash
# Build revive-k4.zip: what someone copies onto the Kindle's drive to install Revive from the
# KUAL menu (installer/INSTALL.txt says how). The result is in revive/target/package/.
set -eu

HERE="$(cd "$(dirname "$0")/.." && pwd)"
TARGET=armv7-unknown-linux-musleabihf
OUT="$HERE/revive/target/package"
ZIP="$OUT/revive-k4.zip"
KINDLE="$OUT/kindle"

# Without the remap, error messages in the programs hold the builder's folder and login names.
(cd "$HERE/revive" && cargo build --release --target "$TARGET" \
    --config "target.$TARGET.rustflags=[\"--remap-path-prefix=$HOME=~\"]")

rm -rf "$KINDLE" "$ZIP"
mkdir -p "$KINDLE/revive/bin" "$KINDLE/revive/install" "$KINDLE/revive/data/calendars" "$KINDLE/revive/wallpapers" "$KINDLE/revive/screens"
cp -r "$HERE/installer/extensions" "$KINDLE/"
cp "$HERE/installer/INSTALL.txt" "$KINDLE/"
cp "$HERE/LICENSE" "$KINDLE/revive/LICENSE.txt"
cp "$HERE/revive/crates/ink-ui/fonts/OFL.txt" "$KINDLE/revive/FONT-LICENSE.txt"
python3 "$HERE/tools/third-party.py" "$TARGET" > "$KINDLE/revive/THIRD-PARTY.txt"
for b in home revive-session; do cp "$HERE/revive/target/$TARGET/release/$b" "$KINDLE/revive/bin/"; done
cp "$HERE/installer/system.sh" "$KINDLE/revive/bin/"
cp "$HERE/installer/splash.png" "$KINDLE/revive/screens/"
cp "$HERE"/rootfs/etc/init.d/revive-{boot,session} "$HERE/revive/plugins/koreader/app.toml" \
   "$HERE"/koreader/plugins/kindlecompanion.koplugin/*.lua "$KINDLE/revive/install/"
cp -r "$HERE/blueprints" "$KINDLE/revive/install/"
echo "Put calendar files (.ics) from Google, Apple or Outlook here. Revive only reads them." > "$KINDLE/revive/data/calendars/README.txt"
echo "Put PNG pictures here (at most 600 x 800) for the sleep screen, a new one each day." > "$KINDLE/revive/wallpapers/README.txt"
# The installer refuses files that did not arrive whole.
(cd "$KINDLE/revive" && find bin install -type f ! -name md5 | sort | while read -r f; do echo "$(md5sum < "$f" | cut -d' ' -f1) $f"; done > install/md5)
(cd "$KINDLE" && zip -qr "$ZIP" .)
echo "$ZIP ($(du -h "$ZIP" | cut -f1))"
