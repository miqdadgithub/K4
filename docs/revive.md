# Revive: a new home screen and apps for the Kindle 4

Revive is a new home screen and a small set of apps for the Kindle 4
non-touch, written in Rust. The source is in [`revive/`](../revive). This page
explains what it does, how it is built and installed, how to get back to the
Amazon UI, and what has been tested. The second half documents the lost first
version (v1), recovered from its compiled programs.

## Notice

Revive is an independent project. It is not affiliated with, endorsed by or
supported by Amazon. Kindle is a trademark of Amazon.com, Inc. Revive does not
include or modify any Amazon software; it runs alongside the original system
and you can always return to it. Use at your own risk.

Revive needs a Kindle 4 that is already jailbroken, with KUAL, MRInstaller
and USBNetwork installed. This project does not describe or host a jailbreak;
see the [MobileRead forums](https://www.mobileread.com/forums/) for that.

## What it does

![Today page on a Kindle 4](images/revive-v2-today-device.png)

*The Today page, captured from a Kindle 4's own screen.*

- **Today page** (the home screen): a top bar with `REVIVE`, a weather slot
  (a placeholder for now), the clock, Wi-Fi and battery; a big clock, the date
  and a greeting; and a **TODAY card** with today's events and the tasks that
  are due or overdue. You can tick a task off right on the card.
- **Calendar**: a month grid (days with something planned have a dot) and the
  agenda of the chosen day. Press Menu for a new event.
- **Tasks**: open tasks first (overdue ones marked), done tasks below. Select
  ticks a task, Right edits it, Menu adds a new one.
- **Event and task editor**: title, date, time, length, repeat, end; each
  value is changed with Left and Right, text with the on-screen keyboard.
- **Repeating events**: daily, weekly on chosen days, monthly or yearly, with
  an optional end date. Changing or deleting a single day of a series
  ("this event only") is supported.
- **On-screen keyboard**: letters, digits and punctuation, Shift and `?123`,
  driven with the 5-way pad.
- **Read** opens KOReader; when you leave KOReader you are back on Revive.
- **More**: hold Select to return to the Amazon UI.
- **Time zone** is read from `/mnt/us/revive/TZ`.
- **Speed:** about 1.3 s from start to the first picture.

| Calendar | Tasks | Editing an event | Keyboard |
|---|---|---|---|
| ![Calendar](images/calendar.png) | ![Tasks](images/tasks.png) | ![Editing an event](images/event-edit.png) | ![Keyboard](images/keyboard.png) |

*These pictures are drawn on a computer by the `preview` tool with sample
data; it is used to check layouts without a Kindle.*

## Your calendar and tasks

Events and tasks are kept in two standard iCalendar files on the Kindle's
user drive:

| File | Contents |
|---|---|
| `/mnt/us/revive/data/calendar.ics` | Events (`VEVENT`) |
| `/mnt/us/revive/data/tasks.ics` | Tasks (`VTODO`) |

To bring in or back up your data, copy these files over SSH, or connect the
Kindle as a USB drive while the Amazon UI is running (they appear as
`revive/data/` on the drive). Revive is careful with them:

- It keeps everything it cannot read (unknown properties, alarms and other
  nested parts) and writes it back unchanged.
- Every save goes to a temporary file first and then replaces the old one;
  the previous version is kept as `calendar.ics.bak` or `tasks.ics.bak`.
- If a file changed on disk since Revive read it (for example, you copied a
  new one over SSH), Revive reloads it before saving, so your copy is not
  overwritten.

## How it is built

```mermaid
flowchart TB
    subgraph apps["Programs (revive/apps)"]
        HOME["home<br/>the screen and its apps"]
        SES["revive-session<br/>boot check, supervisor, hand-offs"]
        PRE["preview<br/>draws screens to PNG on the computer"]
    end
    subgraph crates["Libraries (revive/crates)"]
        CORE["revive-core<br/>paths, settings, hand-off files,<br/>app manifests, layout"]
        CAL["revive-cal<br/>dates, repeats, iCalendar,<br/>safe calendar and task stores"]
        INK["ink-ui<br/>canvas, fonts, widgets,<br/>keyboard, lists, forms, refresh"]
        PLAT["k4-platform<br/>framebuffer, e-ink modes,<br/>keys, lipc (Wi-Fi, battery)"]
    end
    HOME --> CORE & CAL & INK & PLAT
    SES --> CORE & PLAT
    PRE --> HOME
    CORE --> INK & PLAT
    INK --> PLAT
```

It is built as static ARM programs (`armv7-unknown-linux-musleabihf`), so
nothing needs to be installed on the Kindle besides the programs and the two
start-up scripts.

## How a boot works

Two small start-up scripts ([`rootfs/etc/init.d`](../rootfs/etc/init.d)) are
added to the Kindle's root filesystem: `revive-boot` (slot `S94`, just before
the Amazon UI starts) and `revive-session` (slot `S97`). They use the switch
the Kindle's own start-up already honours: if the file
`/mnt/us/DONT_START_FRAMEWORK` exists, the Amazon UI is not started. No
Amazon file is changed.

```mermaid
flowchart TB
    S94["S94 revive-boot<br/>runs revive-session --boot-check"] -->|"ENABLED exists<br/>and Back not held"| FLAG["create DONT_START_FRAMEWORK<br/>(Amazon UI is skipped)"]
    S94 -->|"not enabled,<br/>or Back held"| STOCK["Amazon UI starts as usual"]
    FLAG --> S97["S97 revive-session<br/>starts the supervisor"]
    S97 --> SES["revive-session<br/>(supervisor)"]
    SES -->|"starts"| HOME["home<br/>draws the Today page"]
    HOME -->|"writes next.json"| SES
    SES -->|"Launch Read"| KO["KOReader<br/>(then back to home)"]
    SES -->|"Return to Amazon UI"| STOCK
    SES -->|"home crashed 3 times<br/>in 120 s"| STOCK
```

The supervisor (`revive-session`) does four jobs: the boot check, starting and
restarting `home`, handling hand-offs (`home` asks for KOReader or for the
Amazon UI by writing `/tmp/revive/next.json`), and falling back to the Amazon
UI if `home` keeps crashing. It writes its log to
`/mnt/us/revive/logs/session.log`.

## E-ink notes: update modes

With the Amazon UI stopped, the e-ink driver's default flashes the whole
screen black and white on **every** update, even for a tiny change. The
driver setting `/sys/devices/platform/eink_fb.0/override_upd_mode` chooses
the update mode:

| Value | Effect on the Kindle 4 |
|---|---|
| `0` | The driver's own choice (what the Amazon UI expects). Without the Amazon UI: a flash on every update |
| `1` | Fast black-and-white updates. No flash, but antialiased text looks faint and old screens leave ghosts |
| `2` | Greyscale updates **without** flashing |
| `3` | Greyscale update **with** a full clearing flash |

What Revive does:

- While it runs, `home` uses mode `2` and sets `skip_buffers_equal` to `0`
  (so the driver never skips an update it thinks is unchanged). Text is dark
  and crisp and key presses do not flash.
- It uses mode `3` for one clearing refresh at start, on return from
  KOReader, and on every 8th update, to remove ghosting.
- When it exits, and before the Amazon UI starts, the defaults are restored
  (`override_upd_mode` `0`, `skip_buffers_equal` `1`), so the original system
  never sees the changed values.
- When you switch tabs, the tab-bar strip is refreshed once more to clear the
  ghost of the old highlighted tab.
- Before a hand-off, `home` draws a short card ("Opening KOReader…" or
  "Starting the Amazon UI…") so the screen does not look frozen.

This is documentation of the driver's behaviour only; Revive does not ship a
driver or change the kernel.

## Build, install, enable, disable

You need Rust with the `armv7-unknown-linux-musleabihf` target and SSH access
to the Kindle ([connecting.md](connecting.md)). The scripts are in
[`tools/`](../tools); the Kindle's IP address is the first argument.

```
tools/deploy.sh <ip>            # build and copy home + revive-session to /mnt/us/revive/bin
tools/deploy.sh <ip> --bin home # copy one program only
tools/enable-revive.sh <ip>     # create the ENABLED flag, install the KOReader app entry
tools/disable-revive.sh <ip>    # next boot uses the Amazon UI again
```

The two start-up scripts must be copied once to `/etc/init.d/` on the
Kindle, with the links `/etc/rc5.d/S94revive-boot` and
`/etc/rc5.d/S97revive-session` (the root filesystem is read-only; remount it
read-write with `mntroot rw`, then back with `mntroot ro`).
`enable-revive.sh` checks that they are present before it switches Revive on.
A one-step MRInstaller package that does all of this is planned.

`enable-revive.sh` and `disable-revive.sh` accept only the IP and an optional
`--dry-run`; anything else is a usage error.

To restart the Kindle from SSH, use `shutdown -r now`. On this firmware
`/sbin/reboot` does nothing.

Tests run on the computer with `cargo test` in `revive/`. Screens can be
drawn to PNG with the preview tool, for example
`cargo run -p revive-preview -- --screen calendar`.

## If something goes wrong

Revive does not manage sleep yet (that is Plan 3). **Do not leave it enabled
and unattended for long.** There are four ways back to the Amazon UI:

1. **More tab, then hold Select.** Amazon UI until the next boot.
2. **`tools/disable-revive.sh <ip>`** over SSH. Turns Revive off for good
   (until you enable it again).
3. **Automatic:** if `home` crashes three times within two minutes, the
   supervisor starts the Amazon UI by itself.
4. **Hold Back while the Kindle starts.** That boot uses the Amazon UI.
   **This has not been tested on a device yet**; only the logic is covered by
   tests on the computer. If you rely on it, hold Back from power-on until the
   Amazon UI appears.

There is no watchdog for a program that hangs without crashing; in that case
restart the Kindle (hold the power switch) while holding Back, or run
`tools/disable-revive.sh` once SSH is reachable.

## What has been tested

| Check | Result |
|-------|--------|
| Unit and integration tests on the computer (all crates, supervisor included) | Pass |
| Today page, fonts, time zone, battery and Wi-Fi on the Kindle | Works |
| Keys and tab switching on the Kindle | Works |
| Boot straight into Revive after a restart | Works |
| Read tab to KOReader, exit, back to Revive | Works |
| More, hold Select: Amazon UI for this boot only; after a restart Revive is back | Works |
| Crash fallback (a deliberately crashing `home`) | Works: Amazon UI starts, flag removed, e-ink defaults restored |
| Dark greyscale text without flashing (mode 2) | Works |
| Plan 2 on the Kindle: adding, editing and ticking events and tasks with the 5-way pad | **Not yet walked through on the device** (covered by tests on the computer) |
| Hold Back at boot gives the Amazon UI | **Not tested on a device** |

## Known issues

- If the TODAY card becomes empty at midnight while it has the focus, the
  next Down or Select press is ignored. Press it again.
- No sleep handling yet (Plan 3).
- A `home` that hangs without crashing is not detected.

## History of the work

| Plan | Done | What |
|---|---|---|
| Plan 1: foundation | 10 Dec 2026 | Today page, tab bar, supervisor, boot into Revive, ways back, KOReader round trip, flash-free updates |
| Plan 2: Calendar and Tasks | 13 Dec 2026 | `revive-cal` (dates, repeats, iCalendar, safe stores), keyboard, list and form widgets, Tasks, Calendar, TODAY card, e-ink mode fix |
| Plan 3: power | next | Sleep and wake, sleep screen, weather, clock sync |
| Plan 4: books and more | later | Books list in Read that opens KOReader on the chosen book, Settings, plugins in More, MRInstaller package |

The design and the detailed plans are in [`superpowers/`](superpowers/).

# Revive v1 (recovered from the binaries)

The first version of Revive was written for the Kindle 4 before this
repository existed, and its source code was lost. This part of the page
describes v1 as rebuilt from its two compiled programs (`home` and
`revive-session`), analysed with [REA](https://github.com/morluto/rea) and
Ghidra. Everything here is backed by strings or decompiled code from those
programs; anything that could not be confirmed is marked *unconfirmed*. The v1
programs are not part of this repository; v2 replaces them and keeps their
safety behaviour.

Both were static, stripped 32-bit ARM (EABI5) executables written in Rust.

## Source layout (recovered from panic paths in the binaries)

```
revive/                      (Cargo workspace)
├── apps/
│   ├── home/src/main.rs     → binary "home"
│   └── (session)            → binary "revive-session"
└── crates/
    ├── ink-ui/src/          canvas.rs · text.rs · refresh.rs
    └── k4-platform/src/stock/
                             display.rs · input.rs · sysfs.rs
```

Third-party crates compiled in: `fontdue 0.9.5` and `ttf-parser 0.25.1` (font
rendering), `toml_edit 0.22`, `serde_json 1.0` and `serde`. Revive has no
networking or HTTP crate.

Font: **Noto Sans Bold 2.003** (SIL OFL 1.1), embedded in `home`.

## How the pieces talk

```mermaid
flowchart TB
    subgraph boot["Boot"]
        INIT["/etc/init.d/revive-boot (rc5 S94)"] --> BC["revive-session --boot-check"]
    end
    BC -- "disabled, or Back held" --> STOCK["Amazon UI:<br/>rm /mnt/us/DONT_START_FRAMEWORK<br/>framework starts normally"]
    BC -- "ENABLED and Back not held" --> FLAG["touch /mnt/us/DONT_START_FRAMEWORK<br/>(S95 framework skips the Amazon UI)"]
    FLAG --> SES["revive-session started by<br/>/etc/init.d/revive-session (rc5 S97)<br/>one instance via /tmp/revive/session.pid"]

    SES -- "spawn" --> HOME["home<br/>(full-screen UI on /dev/fb0)"]
    HOME -- "writes /tmp/revive/next.json<br/>Handoff: Launch / LaunchExternal / ReturnToStock" --> SES
    SES -- "LaunchExternal" --> KO["KOReader<br/>/mnt/us/koreader/koreader.sh"]
    SES -- "ReturnToStock" --> STOCK
    SES -- "home keeps crashing" --> STOCK

    PD["powerd<br/>(lipc-wait-event -m com.lab126.powerd)"] -- "goingToScreenSaver<br/>readyToSuspend · resuming" --> SES
    SES -- "home --sleep-screen" --> HOME
    SES -- "lipc-set-prop … rtcWakeup" --> PD
```

### `revive-session` (supervisor)

Recovered behaviour (decompiled function `0x3572c` and its helpers):

1. Picks its directories, which can be overridden with `REVIVE_ROOT`:
   - `/mnt/us/revive`: programs, `bin/`, `logs/session.log` (rotated to `session.log.1`)
   - `/var/local/revive`: `settings.toml` and, *probably*, the `ENABLED` flag (on the root filesystem, *not* visible over USB)
   - `/tmp/revive`: runtime files: the `next.json` hand-off file and `session.pid` (confirmed by the init script)
2. `--boot-check` (called by [`/etc/init.d/revive-boot`](../rootfs/etc/init.d/revive-boot)):
   exits 0 only when Revive is ENABLED and **Back** is not held (it reads
   `/dev/input/event0`). The init script then creates or removes
   `/mnt/us/DONT_START_FRAMEWORK`, which Amazon's own `/etc/init.d/framework`
   already honours. When the user chooses to leave Revive, it logs *"user chose Return to Amazon UI: disabling Revive and starting
   the stock UI"* and runs function `0x35634`, which deletes the
   `DONT_START_FRAMEWORK` flag and runs `/etc/init.d/framework start`.
3. Refuses to start twice (*"another session is already running"*).
4. Runs `home` in a loop. After repeated crashes it logs *"home kept crashing:
   removing DONT_START_FRAMEWORK and starting the stock UI"*. This is a safety
   net so the device can't get stuck on a broken home screen.
5. Listens to powerd through `lipc-wait-event -m com.lab126.powerd` and reads
   `battLevel` through `lipc-get-prop`. For each power event it schedules
   **power actions**: `RenderSleepScreen`, `ResetOverride`, `ArmWake(seconds)`,
   `ResumeForeground` and `RunSync`. It skips all of them while another app
   (KOReader) is in front.

### `home` (the UI)

- Draws straight to `/dev/fb0` and requires an **8-bit-per-pixel**
  framebuffer. It controls e-ink refresh through
  `/sys/devices/platform/eink_fb.0/override_upd_mode` and `skip_buffers_equal`.
- Input: `/dev/input/event0` (keypad: page, home, menu) and
  `/dev/input/event1` (5-way).
- Screen content (strings in `home`):
  - Title **REVIVE**, and a greeting chosen by time: *Good morning / afternoon /
    evening / night*
  - Date and time, using `TZ` from `/mnt/us/revive/TZ` (`CET-1CEST,…`)
  - Battery % and charging state (`battLevel`, `isCharging` from powerd)
  - Wi-Fi state (`cmState == CONNECTED`, `signalStrength` from `com.lab126.wifid`)
  - *"Your Kindle 4, running our own system."*
  - *"Calendar, tasks and study are coming."*
  - **Read**: *"Read opens KOReader."* (or *"KOReader not found"*)
  - **Return to Amazon UI (hold)**: *"Hold Select to return to the Amazon UI"*
- `--sleep-screen` mode draws the sleep image: *"Revive … sleeping … battery …"*

### `settings.toml` keys

Parsed by both programs (function `0x103098` in `home`):

| Key | Meaning (inferred from the name and its use) |
|-----|-----------------------------------|
| `idle_sleep_mins` | Minutes of inactivity before sleeping |
| `wake_interval_mins` | RTC wake interval while asleep |
| `sync_every_n_wakes` | Run a sync every N wakes |
| `min_battery_for_wake` | Don't arm the RTC wake below this battery % |
| `full_refresh_every` | Full e-ink refresh after N partial refreshes |
| `long_press_ms` | Hold time for "hold" actions (Return to Amazon) |
| `text_darkness` | Text contrast / gamma |
| `weather_lat`, `weather_lon` | Location for weather. **Unused**: the binaries contain no network code |

The file lives at `/var/local/revive/settings.toml`. When it does not exist,
Revive runs on built-in defaults.

## Boot hook on the root filesystem

Two scripts, recovered from the device into [`rootfs/etc/init.d/`](../rootfs/etc/init.d):

| Script | rc5 slot | Job |
|--------|----------|-----|
| `revive-boot` | `S94`, just before `S95framework` | Decide Revive or Amazon for this boot through the `DONT_START_FRAMEWORK` flag |
| `revive-session` | `S97`, after `S96boot_finished` | `start`: launch the supervisor if the flag exists. `stop`: kill it and its children, and restore e-ink defaults (`override_upd_mode=0`, `skip_buffers_equal=1`) |

So Revive **does not modify Amazon's files**. It reuses the official
`DONT_START_FRAMEWORK` switch, which makes switching back to Amazon safe and
reversible.

## Reproducing this analysis

See [reverse-engineering.md](reverse-engineering.md).
