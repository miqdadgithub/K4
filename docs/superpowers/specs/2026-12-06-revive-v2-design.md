# Revive v2: design

Date: 2026-12-06 · Status: draft for approval (owner's answers to the review questions included)

## Intent

Turn a Kindle 4 that Amazon no longer supports into a modern, beautiful
little system of our own, so the owner (and later other K4 owners on GitHub)
keep using the device instead of throwing it away. Revive already exists and
works. Its Rust source was lost, so v2 **continues Revive**: it keeps
everything Revive got right (see "Inherited from Revive v1") and rebuilds it
as source code in this repository, with an app structure that can grow
through plugins.

What the owner asked for, in their words: *modern, beautiful, crisp*; *a
structure like tabs*; KOReader as the reading app; books; a calendar where you
can add events; a to-do list connected with the calendar; free open-source
weather; a top bar with battery, internet, the name REVIVE, weather and clock;
"basic stuff first"; flexibility to change or add things later.

## Goals

1. Boot straight into Revive instead of the Amazon UI, with a guaranteed way
   back (hold **Back** during boot; automatic fallback if Revive keeps
   crashing).
2. Home layout **A, "Today + tab bar"** (mockup agreed on 2026-12-06):
   - **Top bar:** `REVIVE` on the left; on the right weather (icon +
     temperature), clock, Wi-Fi state, battery.
   - **Today page:** large clock, full date, greeting, weather summary
     (current, high/low); a TODAY card with today's events and the tasks due
     today (tasks can be ticked off here); a CONTINUE READING card (last book,
     progress) that opens KOReader on that book.
   - **Bottom tab bar:** Home · Read · Calendar · Tasks · More. *More* holds
     Books, Weather, Settings and any installed plugins.
3. Core apps, built into Revive:
   - **Calendar:** month and day views; add, edit and delete events on the
     Kindle. Events can be timed or **all-day**, and can **repeat** (daily,
     weekly on chosen weekdays, monthly, yearly, with an optional end).
     Editing a repeating event asks "this one or all". Importing calendars
     from other apps is not in v2.
   - **Tasks:** to-do list; add, edit, complete and delete on the Kindle. A
     task with a due date also appears on that day in Calendar and on Today.
   - **Weather:** current conditions plus a short forecast from
     **Open-Meteo** (free, open data, no account) for a location set in
     Settings; cached so it shows when offline.
   - **Books:** list of books on the Kindle (default folder
     `/mnt/us/documents`); choosing one opens it in KOReader.
   - **Settings:** at least location (for weather), time zone, Wi-Fi on/off,
     text darkness, full-refresh frequency, sleep timing, home layout (only
     "Today" is offered at first), and "Return to Amazon UI".
4. **On-Kindle text entry:** an on-screen QWERTY keyboard driven by the
   5-way pad, plus quick-pick rows for dates and times (Today, Tomorrow,
   +1 h, common hours) so most entries need little typing.
5. **Plugins (external apps):** any folder `/mnt/us/revive/apps/<id>/`
   with an `app.toml` manifest becomes an app in *More* (or, if the manifest
   asks, a tab). Revive launches it as a separate program and returns to
   home when it exits. **KOReader is the first plugin** (it is also the
   *Read* tab).
6. **Swappable home layout:** the layout is a separate component on top of
   the same set of apps, so layouts B (app grid) and C (side tabs) can be
   added later and chosen in Settings without changing the apps.
7. **Crisp and beautiful:** anti-aliased text with a darkness/contrast
   setting, consistent spacing and type scale, clean selection highlight
   (inverted black block, as in the mockup), and refresh handling that avoids
   ghosting without flashing on every key press.
8. **Data ready for sync later:** events and tasks are stored as standard
   **iCalendar** (`VEVENT`, `VTODO`) on the user partition, so phone or
   computer sync can be added later without changing the data, and files can
   be copied over USB meanwhile.

## Non-goals (for v2)

- Phone or computer sync (CalDAV or anything else). Only the storage format
  is prepared for it.
- Importing calendar files from other apps.
- Layouts B and C (only the plumbing to add them).
- A reader of our own. KOReader does the reading.
- Fixing USB-cable networking (low priority; development uses SSH over Wi-Fi).
- Touch support (the K4 has none) and front-light control (the K4 has none;
  "brightness" means text darkness and contrast).

## Anti-goals: failing even if it technically works

- **Bricking risk.** Nothing deletes or modifies Amazon's files. Switching
  happens only through Amazon's own `/mnt/us/DONT_START_FRAMEWORK` switch, as
  Revive v1 did. The hold-Back escape and the crash fallback must work in
  every build.
- **Looking like a generic dev tool or like KOReader.** It must look like
  its own designed system.
- **Sluggish or flashy.** Moving the selection must feel immediate and must
  not black-flash the whole screen.
- **Draining the battery.** Revive must still let the device sleep, and
  background work (weather) happens only during short wakes.
- **Losing the owner's data.** Events, tasks and settings must survive
  crashes and power loss (atomic writes).

## Constraints (facts about the device)

| | |
|---|---|
| Firmware | Kindle 4.1.4, kernel 2.6.31-rt11-lab126, BusyBox 1.7.2, old glibc. Ship **static** binaries (Revive v1 did) |
| CPU / RAM | i.MX50 Cortex-A8 800 MHz, NEON + VFPv3; 256 MB RAM shared with system services |
| Display | `/dev/fb0` 600×800, **8 bpp**, stride 600, 16 grey levels. Refresh control through `/sys/devices/platform/eink_fb.0/override_upd_mode` and `skip_buffers_equal` (used by v1); deeper control through the eink_fb ioctls |
| Input | `/dev/input/event0` `tequila-keypad` (page buttons, Home, Menu, Back, keyboard key), `event1` `fiveway`, `event2` `volume` |
| System services | Amazon's `powerd`, `wifid` and lipc keep running with the framework off. v1 used `lipc-get-prop`, `lipc-set-prop` and `lipc-wait-event` (`battLevel`, `isCharging`, `rtcWakeup`, `cmState`, `signalStrength`, events `goingToScreenSaver`, `readyToSuspend`, `suspending`, `resuming`) |
| Wi-Fi | 2.4 GHz only; the firmware turns Wi-Fi off on suspend |
| Storage | Root filesystem read-only by default (`mntroot rw` to install the init scripts). `/var/local` 31 MB persistent. User partition `/mnt/us` 1.4 GB FAT (no permissions or symlinks; case-insensitive) |
| Boot hook | Existing, recovered verbatim: `/etc/init.d/revive-boot` (rc5 S94) and `revive-session` (S97). v2 keeps this contract |
| Fonts | Only OFL or similarly licensed fonts may be shipped. The Amazon fonts on the device (Caecilia, Helvetica, Futura…) must not be redistributed |
| Development | Build on the computer, deploy over SSH (Wi-Fi). The Kindle sleeps and drops Wi-Fi, so development needs a "stay awake" switch |

## Approaches considered

1. **One Rust program, all apps built in.** Fastest and most consistent, but
   any new app requires rebuilding Revive, so no real plugins.
2. **Build inside KOReader (Lua plugins + launcher).** Quickest start
   (keyboard, menus and fonts exist), but it would look and feel like
   KOReader, start slower, use more memory, and the design would be boxed in
   by KOReader's widgets. That works against "modern, beautiful, ours".
3. **Rust shell with built-in core apps + external plugins via manifest.**
   ← **chosen by the owner.** Core apps get Approach 1's speed and polish;
   anything else is a separate program described by `app.toml`, launched
   through the hand-off mechanism v1 already used for KOReader. A crashing
   plugin cannot take the home screen down.

## Inherited from Revive v1 (must keep)

From the reverse-engineered binaries and init scripts
([revive.md](../../revive.md)):

- Two programs: **`revive-session`** (supervisor: one instance, starts
  `home`, restarts it, handles power events and hand-offs) and **`home`**
  (the UI).
- `revive-session --boot-check`: exit 0 only if Revive is enabled and Back is
  not held. Used by `/etc/init.d/revive-boot` to create or remove
  `/mnt/us/DONT_START_FRAMEWORK`.
- Crash-loop fallback: remove the flag and run `/etc/init.d/framework start`.
  (v2 change: "Return to Amazon UI" no longer disables Revive for future
  boots; see the decisions table.)
- Hand-off file `/tmp/revive/next.json` with `Launch`, `LaunchExternal` and
  `ReturnToStock`. "Return to Amazon UI" by holding Select on the home screen.
- Power actions on powerd events: render the sleep screen, arm the RTC wake,
  resume, run periodic sync; all skipped while an external app is in front.
- Paths: `/mnt/us/revive` (programs, logs, TZ), `/var/local/revive`
  (`settings.toml`, enable flag), `/tmp/revive` (pid, hand-off).
- Settings keys (keep their names): `idle_sleep_mins`, `wake_interval_mins`,
  `sync_every_n_wakes`, `min_battery_for_wake`, `full_refresh_every`,
  `long_press_ms`, `text_darkness`, `weather_lat`, `weather_lon`.
- Source layout as a Cargo workspace: `apps/home`, `apps/session`,
  `crates/ink-ui` (canvas, text, refresh), `crates/k4-platform`
  (display, input, sysfs/lipc).
- The recovered v1 binaries were kept as a fallback during development (they
  are no longer part of this repository; `tools/deploy.sh` keeps a copy on the
  device in `/mnt/us/revive/bin-v1` if one exists).

## Design decisions made in the conversation

| Decision | Choice |
|----------|--------|
| Product name in the UI | **REVIVE** |
| Home layout | A · Today + tab bar; layout is swappable (B and C later via Settings) |
| Reading | KOReader, as a plugin and the *Read* tab |
| Event and task entry | On the Kindle first (5-way keyboard + quick picks); phone and computer later |
| Calendar ↔ tasks | Tasks with a due date appear in Calendar and Today |
| Weather source | Open-Meteo |
| Data format | iCalendar on the user partition |
| Calendar scope | One-time, all-day and **repeating** events (`RRULE`, `EXDATE` for "this one" edits). Only files Revive wrote need to round-trip; importing Google/Apple/Thunderbird files is out of v2 |
| "Return to Amazon UI" | **This boot only.** The next boot returns to Revive. Separately, Settings → "Disable Revive" turns it off permanently, and a KUAL entry "Enable Revive" turns it back on |
| Sleep screen | Default: a **Kindle Companion wallpaper** (rotating through the chosen collection) with a small strip showing the time it went to sleep and the battery. Settings option: the frozen Today page |
| Build approach | 3 · Rust shell + built-in core apps + manifest plugins |

## Calls made by Claude (open to correction)

- **Language and toolchain:** Rust (as in v1), cross-compiled for 32-bit ARM,
  statically linked (musl), keeping v1's crates where sensible (`fontdue`,
  `toml_edit`, `serde_json`).
- **Clock:** 24-hour format by default (the device is in CET), changeable in
  Settings.
- **Data location:** `/mnt/us/revive/data/calendar.ics` and `tasks.ics`, on
  the user partition so they're visible over USB and easy to back up.
- **Default font:** Noto Sans (v1 used Noto Sans Bold), adding Regular and
  other weights. More OFL font choices can come later in Settings.
- **Host preview:** the UI library also renders to PNG on the computer, so
  screens can be designed, reviewed and screenshot-tested without the
  device, and the README can show real screenshots.
- **Getting `.ics` files on and off the device in v2:** over SSH/scp, or by
  switching to the Amazon UI and using USB-drive mode. Revive v2 does **not**
  implement its own USB-drive mode: that would mean releasing `/mnt/us`
  while Revive runs from it, which is risky. Proper sync is a later feature.
- **Continue Reading data:** a small addition to the existing Kindle
  Companion KOReader plugin writes `/mnt/us/revive/data/last-book.json`
  (path, title, percent) on close. If that file is missing, Revive falls back
  to reading KOReader's `history.lua`.
- **Time keeping:** Revive sets the system clock from the network when Wi-Fi
  is up (NTP via BusyBox `ntpd`/`rdate` if present, otherwise the HTTP `Date`
  header of the weather request), and Settings offers setting date and time
  by hand.
- **Power for plugins:** the manifest has `handles_power = true|false`
  (default `false`). With `false`, revive-session keeps managing idle, sleep
  screen and suspend while the plugin is in front. KOReader's manifest says
  `true` (as v1 assumed).
- **Other people's Kindle 4s:** design for any K4 on firmware 4.1.x (silver
  and black), detect missing pieces (KOReader not installed → the Read tab
  shows how to install it), and ship the installer as an MRInstaller package.
  Testing in v2 happens on this one device.
- **Power and wake spike early:** before building weather refresh-in-sleep,
  run a short throwaway test proving RTC wake → Wi-Fi up → fetch → redraw →
  sleep. If it can't be made reliable, weather and clock refresh only while
  the device is awake and on each wake from a button press.
- **Plugin manifest (minimum):** `id`, `name`, `exec` (path relative to the
  app folder), optional `args`, optional `icon` (PNG, greyscale), optional
  `placement = "tab" | "more"`. KOReader's manifest points to
  `/mnt/us/koreader/koreader.sh`.

## Left to the builder

- Internal module boundaries beyond the workspace layout above; widget API.
- Exact visual styling within the agreed look (type scale, spacing, icons),
  provided it stays crisp, greyscale and consistent.
- How refresh modes are picked per screen region (partial vs. full, the
  e-ink waveform choice), within the "no full flash on every key" rule.
- How weather is fetched (a Rust HTTPS client with bundled root
  certificates, or the `curl` shipped by USBNetwork), as long as it works
  without Amazon services and only during wakes.
- Keyboard layout details and the quick-pick sets.
- Installer and uninstaller mechanics (KUAL entry and/or MRInstaller
  package), as long as installing never touches Amazon files beyond the two
  init scripts and their rc5 links.

## Success looks like

- Power on → Revive Today page with no Amazon UI, and holding Back at boot
  reliably brings Amazon back.
- Owner can add an event and a dated task on the Kindle, see both on Today
  and in Calendar, tick the task off, and find both in the `.ics` files
  (copied over SSH, or over USB from the Amazon UI).
- Weather shows in the top bar and on Today, and stays (cached) offline.
- Read and Continue Reading open KOReader, and exiting KOReader returns to
  Revive.
- Dropping a folder with `app.toml` into `/mnt/us/revive/apps/` adds an app
  to *More* without rebuilding Revive.
- Screenshots in the README look like the agreed mockup, with sharp text and
  no ghosting after normal use.
