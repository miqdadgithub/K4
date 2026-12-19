# Revive v2 · Plan 3: Settings, sleep, weather, books, darker text

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Revive becomes the whole system on the Kindle 4: its own Settings (name, location, Wi-Fi, text darkness, restart), proper sleep and wake on the power switch, weather from the internet, a Books tab that opens a book straight in KOReader and returns to Revive when the book closes, darker and faster text.

**Architecture:** Same workspace. `k4-platform` gains power events (lipc), Wi-Fi switch and a small HTTP GET (BusyBox `wget`); `ink-ui` gains subset fonts in Medium/Bold and a stronger darkness curve; `revive-core` gains settings keys and a weather model; `apps/home` gets Books, Settings, weather and a sleep screen; `apps/session` forwards power events to `home` with signals. The Kindle Companion KOReader plugin learns to quit KOReader when a book opened from Revive is closed.

**Spec:** [`../specs/2026-12-06-revive-v2-design.md`](../specs/2026-12-06-revive-v2-design.md). Owner feedback 2026-12-19 overrides it where they differ (below).

## Owner feedback driving this plan (2026-12-19)

Text too faint (also in KOReader); no Settings in Revive; can't sleep (power switch leaves a white screen); restart shows a broken counter; greeting has no name; no weather; Read should show books and be "integrated" with KOReader; remove the Amazon ("Kindle") part from daily use — Amazon only reachable deliberately; faster, more beautiful.

## Device facts (measured 2026-12-19)

- `lipc-wait-event -m com.lab126.powerd '*'` prints one line per event: `goingToScreenSaver 2`, `outOfScreenSaver 1`, `userShutdown`, `outOfShutdown 1`, plus `readyToSuspend`, `suspending`, `resuming` (v1). powerd already runs the idle timer (10 min) and the power switch; nothing draws today, so the panel is left white.
- `lipc-set-prop com.lab126.powerd wakeUp 1` leaves the screensaver. `lipc-get-prop com.lab126.powerd state` → `active` / `screenSaver`.
- Wi-Fi: `lipc-get-prop -i com.lab126.cmd wirelessEnable` (1/0), set with `lipc-set-prop -i com.lab126.cmd wirelessEnable 0|1`; state `com.lab126.wifid cmState`.
- BusyBox `wget -q -O - <http-url>` works; HTTPS does not. `http://ip-api.com/json/?fields=status,city,lat,lon` → `{"status":"success","city":"Torino","lat":45.0705,"lon":7.68682}`. `http://api.open-meteo.com/v1/forecast?...` answers over plain HTTP.
- No `/usr/share/zoneinfo`; `/mnt/us/revive/TZ` holds a POSIX TZ string (`CET-1CEST,M3.5.0,M10.5.0/3`) — keep it.
- Wallpapers: `/mnt/us/KindleCompanion/wallpapers/{anime,classic,cute,mix}/*.png|jpg` (67 files).
- KOReader: `/mnt/us/koreader/koreader.sh [file]` opens a file directly; history in `/mnt/us/koreader/history.lua`; per-book progress in `<book>.sdr/metadata.<ext>.lua` (`["percent_finished"] = 0.42`).
- Fonts: `pyftsubset` (fonttools, via `uvx --from fonttools pyftsubset`) cuts Noto Sans Medium/Bold to ~44 KB each for the Latin set; today's full fonts take 1.1 s to load on every `home` start.

## Global Constraints

- All Plan 1–2 constraints hold (never modify Amazon files; paths; e-ink modes: run in `override_upd_mode` 2 + `skip_buffers_equal` 0, clear with mode 3, restore 0/1 on exit; never panic on bad files; atomic saves).
- Tabs, in order: `Home · Books · Calendar · Tasks · Settings` (Settings replaces More; Books replaces Read). Plugins with `app.toml` are listed under Settings → Apps.
- The Amazon interface is reachable only deliberately: hold **Back** while booting (unchanged), or Settings → Advanced → `Start the Amazon interface (until restart)` with a hold-to-confirm. "Return to Amazon UI" disappears from everyday screens.
- Settings keys (new, in `settings.toml`): `user_name` (string, default empty), `location_mode` (`"auto"` | `"manual"`, default auto), `location_name` (string), `weather_lat`/`weather_lon` (existing), `temp_unit` (`"c"` | `"f"`, default c), `wifi_on_wake` (bool, default true). Existing: `text_darkness` (0..=10, default **9**), `clock_24h`, `full_refresh_every`, `idle_sleep_mins`.
- Greeting: `Good evening, <name>` when `user_name` is set, else `Good evening`.
- Network: plain HTTP only, through BusyBox `/usr/bin/wget` with a 15 s timeout; never block the UI thread longer than one poll tick — fetches run in a child process / thread. Weather cache: `/mnt/us/revive/data/weather.json` (shown offline with its age). Refresh at most every 30 min while awake and Wi-Fi is connected.
- Power: `home` draws the sleep screen on `SIGUSR1` and redraws fully on `SIGUSR2`; `revive-session` turns powerd events into those signals (`goingToScreenSaver` → USR1, `outOfScreenSaver`/`resuming` → USR2, `userShutdown` → `SIGHUP` = draw "Restarting…" screen). While an external app with `handles_power = true` (KOReader) is in front, events are not forwarded.
- Text: body text uses Noto Sans **Medium**, headings Bold, both subset to Latin (+ `° ↻ – — … € ← → ↑ ↓`); licence file kept.

## Review Focus

1. **No network / slow network / garbage JSON** → Today shows the cached weather with its age, or `—`; nothing hangs, nothing panics.
2. **Power events while editing or while KOReader is open** → no lost edits; sleep screen never drawn over KOReader; after wake the screen is fully redrawn, no white page.
3. **Books folder with hundreds of files, odd names, missing `.sdr`, unreadable files** → list stays responsive, sorted, no panic.
4. **Corrupt settings / empty name / 200-char name** → defaults, greeting cut with `…`.
5. **Restart / turn-off actions** → always confirmed with a hold; never reachable by an accidental tap.

---

### Task 1: Darker, faster text

**Files:** `revive/crates/ink-ui/fonts/` (replace `NotoSans-Regular.ttf`/`NotoSans-Bold.ttf` with subset `NotoSans-Medium.ttf`/`NotoSans-Bold.ttf`, update `SOURCES.txt`, keep `OFL.txt`), `crates/ink-ui/src/text.rs`, `tools/subset-fonts.sh` (new), `crates/revive-core/src/settings.rs` (default darkness 9).

- `Weight::Regular` maps to Medium. `alpha(coverage, darkness)`: keep the gamma for 0..=6; above 6 add a contrast stretch so stems turn solid black: `a = clamp((c^g - t) / (1 - t), 0, 1)` with `t = (darkness - 6) * 0.05` (darkness 10 → t 0.2). Tests: monotonic in darkness; coverage 255 → ink; coverage 0 → white; darkness 10 at coverage 128 ≤ grey 40.
- `tools/subset-fonts.sh` documents/reproduces the subset (`uvx --from fonttools pyftsubset … --unicodes=U+0020-007E,U+00A0-017F,U+2010-2027,U+2030-203A,U+20AC,U+2122,U+2190-2193,U+21BB,U+2212,U+00B0`).
- Measure `Fonts::embedded()` on the host before/after (report), and on the device via `REVIVE_TIMING=1`.
- Regenerate preview PNGs; look at them.

### Task 2: Settings model, name greeting, tab change

**Files:** `crates/revive-core/src/settings.rs`, `clock.rs`/`apps/home/src/today.rs` (greeting with name), `apps/home/src/shell.rs` (tab list), `crates/ink-ui/src/widgets/icons.rs` (`Icon::Books`, `Icon::Settings` — simple vector shapes), `crates/revive-core/src/layout.rs` (`tab_icon`).

- New settings keys per Global Constraints, round-trip tests incl. wrong types; `greeting_line(hour, name) -> String`.
- Shell builds `Home · Books · Calendar · Tasks · Settings`; until Tasks 3/5 land, Books and Settings may be placeholders. More app code is removed; plugins move to Settings → Apps (Task 3).

### Task 3: Settings app

**Files:** `apps/home/src/settings_app.rs` (+ split if > 500 lines), `crates/k4-platform/src/system.rs` (new: `wifi_enabled() -> io::Result<bool>`, `set_wifi(bool)`, `restart()` = spawn `/sbin/shutdown -r now`, `power_off()` = `/sbin/shutdown -h now`, all with an injectable command runner for tests).

Rows (form widget; Left/Right change choices, Select edits text with the keyboard, changes save at once via `save_settings`):
`Your name` · `Location` (`Automatic (Torino)` / `Manual…` — manual: type a city, resolved later by Task 4; show the coordinates) · `Temperature` (°C/°F) · `Wi-Fi` (On/Off, live) · `Clock` (24-hour/12-hour) · `Text darkness` (0–10, with a live sample line drawn under the row) · `Full refresh every` (4/8/12/16 updates) · `Apps` (plugins from `app.toml`, Select launches) · `Restart Kindle` (hold Select) · `Turn off` (hold Select) · `Advanced ›` → `Start the Amazon interface (until restart)` (hold Select) and `Disable Revive` (hold Select; removes `ENABLED`, next boot is Amazon). `About` row: Revive version, battery %, free space.
- Tests with a fake command runner: Wi-Fi toggle calls `lipc-set-prop -i com.lab126.cmd wirelessEnable 0`; Restart requires Hold, Tap does nothing; settings file updated after each change; darkness change redraws the sample.

### Task 4: Weather and location

**Files:** `crates/k4-platform/src/http.rs` (`http_get(url, timeout_s) -> io::Result<String>` via `/usr/bin/wget -q -T <t> -O -`, env `REVIVE_WGET` overrides the binary for tests), `crates/revive-core/src/weather.rs` (parse ip-api + Open-Meteo JSON with serde_json; `Weather { temp_c, code, high_c, low_c, fetched_unix, place }`; `describe(code) -> (&str, Icon)`; cache read/write), `apps/home/src/weather_task.rs` (background thread: every 30 min if Wi-Fi connected; auto location from ip-api once per day; manual city via `http://geocoding-api.open-meteo.com/v1/search?name=<city>&count=1`), top bar + Today line `Cloudy · 12° · H 14° L 6°` (°F when chosen).
- Open-Meteo URL: `http://api.open-meteo.com/v1/forecast?latitude=<lat>&longitude=<lon>&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1`.
- Tests: parse real sample JSON (commit fixtures), garbage JSON → error, stale cache shows age (`12° · 3 h ago`), unit conversion; a fake `REVIVE_WGET` script for the thread.

### Task 5: Books tab and KOReader integration

**Files:** `apps/home/src/books.rs`, `crates/revive-core/src/books.rs` (`scan_books(root) -> Vec<Book { path, title, ext, percent: Option<f32>, last_opened: Option<u64> }>` — recursive under `/mnt/us/documents`, extensions epub/pdf/mobi/azw/azw3/fb2/txt/djvu/cbz, skip `.sdr` dirs, title from file name without extension, percent from `<book>.sdr/metadata.<ext>.lua` `percent_finished`, last opened = mtime of that metadata file; sort: opened books by last opened desc, then the rest by title), `koreader/plugins/kindlecompanion.koplugin/main.lua` (when env `REVIVE_LAUNCHED=1`, closing a document quits KOReader → back to Revive), session passes `REVIVE_LAUNCHED=1` to external apps, Today gets a `CONTINUE READING` card (most recent opened book, `42 %`, Select opens it).
- Books list: header `Books` + count, rows `title` with detail `42 %`/`new`, page keys page, Select → `Handoff::LaunchExternal { program: koreader.sh, args: [path] }`, Menu → open KOReader's own library (no args).
- Tests: scan a temp tree (nested folders, `.sdr` metadata with percent, junk files, 500 files under 200 ms on host), order rules, Today card shows the latest book.
- Also set KOReader's default text weight a step bolder if the setting key is absent (`["font_base_weight"] = 0.5` or the documented key for this version — check `/mnt/us/koreader` sources; skip if unclear and report).

### Task 6: Sleep, wake and restart screens

**Files:** `apps/session/src/power.rs` (spawn `lipc-wait-event -m com.lab126.powerd goingToScreenSaver,outOfScreenSaver,resuming,userShutdown,outOfShutdown`, map lines to signals for the current `home` pid; restart the watcher if it dies; ignore while an external app with `handles_power` runs), `apps/home/src/sleep.rs` (sleep screen: a wallpaper from `/mnt/us/revive/wallpapers/*.png` rotating by day, else a designed text screen; a 72 px strip at the bottom with `Sleeping · 21:14 · 89 %`), signal handling in `apps/home/src/main.rs` (USR1 → clean-draw sleep screen, stop clock redraws and input handling; USR2 → full clean redraw; HUP → "Restarting…" screen), `tools/convert-wallpapers.sh` (host: magick → 600×800 8-bit grey PNG into `/mnt/us/revive/wallpapers/`), device PNG decoding with the `png` crate (no longer host-only).
- Wi-Fi: on sleep nothing extra (powerd suspends); on wake, if `wifi_on_wake` and Wi-Fi is off, turn it on.
- Tests: event line parsing; home state machine (awake → sleeping → awake) with a fake display: sleep screen is a clean refresh, wake is a clean refresh of the current tab, key events while sleeping are ignored; wallpaper decode of a fixture PNG.

### Task 7: On the Kindle, docs, push

- Deploy, convert wallpapers, restart home; with the owner: text darkness (try 7–10), Settings rows (name, Wi-Fi off/on, restart via hold), weather appears, Books → open a book → close it → back in Revive with progress shown, power switch → sleep screen → wake → redrawn, hold-power restart screen.
- Update README/docs (Settings, Books, sleep, weather; Amazon notice unchanged), screenshots, push.

---

### Task 5b: Library browser with folders and a remembered place (owner request 2026-12-19)

Owner: "make it look like KOReader … see the folders and the books … I have to go into KOReader and exit KOReader". KOReader stays the page renderer only; Revive owns all browsing.

- Books tab = folder browser of `/mnt/us/documents`: header shows the path (`Books › Want to Read`), rows: `‹ Recent` (books with progress, newest first) at the top level, then folders (folder icon, item count), then books (title · progress). Select opens a folder/book; Back goes up one level (at the top level Back leaves the tab as now); Menu opens a small menu: `Sort: Recent / Title`, `Open KOReader library`.
- Remembered place: before a hand-off, `home` writes `/tmp/revive/ui-state.json` (selected tab, Books folder, selected path); on start it restores it if younger than 1 day. Returning from a book lands on the same tab, folder and book. Corrupt/missing file → defaults.
- KOReader's Home key in a Revive-launched session also returns to Revive (the plugin already quits on file-manager entry — verify, document).
- Tests: folder navigation up/down, empty folders, hidden/`.sdr` skipped, deep paths cut with `…`, state round-trip, stale state ignored.

### Task 5c: Cover view

- EPUB covers: read the zip (OPF `cover`/`cover-image` manifest item or first image), decode JPEG/PNG (pure-Rust `jpeg-decoder`/`png` + `miniz_oxide`/a small zip reader — no C), scale to 150×200 greyscale with dithering, cache at `/mnt/us/revive/cache/covers/<hash>.png` (built lazily, a few per tick, never blocking a key press > 50 ms). PDFs/others: generated typographic cover (title, author, border).
- Books view toggle `List / Covers` (Menu); covers grid 3×3 per page with the title under each, selection = thick black frame; page keys page.
- Tests: cover extraction from a fixture EPUB, broken zip → generated cover, cache reuse.
