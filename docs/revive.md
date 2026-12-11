# Revive: our own home screen (reverse-engineered)

> **The source code of Revive v1 was lost.** The v1 parts of this page are rebuilt from the two
> compiled programs found on the Kindle (`/mnt/us/revive/bin/`), analysed with
> [REA](https://github.com/morluto/rea) and Ghidra 12.2. Everything here is
> backed by strings or decompiled code from those binaries. Anything we could
> not confirm is marked *unconfirmed*.

| File | Size | SHA-256 |
|------|------|---------|
| [`prebuilt/revive/home`](../prebuilt/revive/home) | 1 361 492 B | `4551a2f3…3b5209` (see `SHA256SUMS`) |
| [`prebuilt/revive/revive-session`](../prebuilt/revive/revive-session) | 612 900 B | `293675a1…82edb` |

Both are static, stripped 32-bit ARM (EABI5) executables written in **Rust**
(rustc 1.100.1, 2026-11-25), built on 4 Dec 2026.

## Revive v2 (new source code, 10 Dec 2026)

Revive v2 is a clean rewrite in Rust, with the source in this repo under
[`revive/`](../revive). It replaces the lost v1 source and keeps all of v1's
safety behaviour. The rest of this page describes v1 as recovered from its
binaries; v2 is meant to be a drop-in replacement for those two programs.

![Today page on the Kindle 4](images/revive-v2-today-device.png)

*The Today page, captured from the Kindle's own screen. The weather slot shows
a placeholder until weather support arrives.*

### What it does today

- **Today page** (the home screen): a top bar with `REVIVE`, a weather
  placeholder, the clock, Wi-Fi and battery; a big clock, the date and a
  greeting; and a TODAY card ("Nothing planned today" for now).
- **Tab bar** at the bottom: Home, Read, Calendar, Tasks, More. Only Home,
  Read and More do something yet. Read opens KOReader.
- **Keys** (checked on the device): Up, Select, Back and the right page-next
  button. Left and Right move between tabs.
- **Return to Amazon UI**: More, then hold Select. This affects the current
  boot only.
- **Time zone** is read from `/mnt/us/revive/TZ`.
- **Speed:** about 1.3 s from start to the first picture on the Kindle. Most
  of that (1.1 s) is loading the font.

For comparison, this is what the same page looks like when rendered on the
computer with the `preview` tool (the pictures are used to check the layout
without a Kindle):

![Today page rendered on the computer](images/revive-v2-today-preview.png)

### How it is built

```mermaid
flowchart TB
    subgraph apps["Programs (revive/apps)"]
        HOME["home<br/>the screen and its pages"]
        SES["revive-session<br/>boot check, supervisor, hand-offs"]
        PRE["preview<br/>draws pages to PNG on the computer"]
    end
    subgraph crates["Libraries (revive/crates)"]
        CORE["revive-core<br/>paths, settings, hand-off files,<br/>app manifests, layout"]
        INK["ink-ui<br/>canvas, fonts, widgets,<br/>refresh policy"]
        PLAT["k4-platform<br/>framebuffer, e-ink refresh,<br/>keys, lipc (Wi-Fi, battery)"]
    end
    HOME --> CORE & INK & PLAT
    SES --> CORE & PLAT
    PRE --> HOME
    PRE --> CORE & INK
    CORE --> INK & PLAT
    INK --> PLAT
```

It is built as static ARM programs (`armv7-unknown-linux-musleabihf`), so
nothing needs to be installed on the Kindle besides the two files.

### How a boot works

The two boot scripts from v1 (`S94revive-boot`, `S97revive-session`) are
unchanged. Only the programs behind them are new.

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

### E-ink finding: flashing on every update

While the Amazon framework is stopped, the e-ink driver setting
`/sys/devices/platform/eink_fb.0/override_upd_mode` is `0`. In that state
**every** screen update flashes the whole screen, even for a tiny change.
Setting it to `1` gives real partial updates with no flash. A full refresh
every 8th update still works to clear ghosts.

So `home` sets it to `1` while it runs and back to `0` when it exits. The
supervisor also resets it (and `skip_buffers_equal` to `1`) before it starts
the Amazon UI, so the stock system never sees the changed value.

Two more display details:

- When you switch tabs, the screen updates partially and then the tab bar
  strip alone is refreshed once more, to clear the ghost of the old
  highlighted tab. Only that strip flashes.
- Text is drawn darker than in v1 (`text_darkness` now defaults to 8, and the
  grey secondary text is darker).
- On start and on every 8th update, `home` switches the override to `0` around
  the full refresh so it really clears the screen, then back to `1`. (This
  last fix has not been confirmed on the device yet.)
- Before a hand-off, `home` draws a short card ("Opening KOReader…" or
  "Starting the Amazon UI…") so the screen does not look frozen.

### Build, install, enable, disable

You need Rust with the `armv7-unknown-linux-musleabihf` target and SSH access
to the Kindle ([connecting.md](connecting.md)). The scripts are in
[`tools/`](../tools); the Kindle's IP address is the only argument.

```
tools/deploy.sh <ip>            # build and copy home + revive-session to /mnt/us/revive/bin
tools/enable-revive.sh <ip>     # create the ENABLED flag, install the KOReader app entry
tools/disable-revive.sh <ip>    # next boot uses the Amazon UI again
```

`enable-revive.sh` and `disable-revive.sh` accept only the IP and an optional
`--dry-run` as the second argument; anything else is a usage error.

To reboot the Kindle from SSH, use `shutdown -r now`. On this firmware
`/sbin/reboot` does nothing (it is a "soft reboot").

On the first deploy, the v1 programs are copied to `/mnt/us/revive/bin-v1`.
Tests run on the computer with `cargo test` in `revive/`.

### If something goes wrong

Revive does not manage sleep yet (that is the next plan). **Do not leave it
enabled and unattended for long.** There are three ways back to the Amazon UI:

1. **Hold Back while the Kindle boots.** That boot is meant to use the Amazon
   UI. **This has not been tested on the device**; only the logic is covered by
   tests on the computer. If you rely on it, hold Back from power-on until the
   Amazon UI appears.
2. **More tab, then hold Select.** Returns to the Amazon UI until the next boot.
3. **`tools/disable-revive.sh <ip>`** over SSH. Turns Revive off for good (until
   you enable it again).

If `home` crashes three times within two minutes, the supervisor starts the
Amazon UI by itself. There is no watchdog for a program that hangs without
crashing; in that case do a hard reset and hold Back from power-on until the
Amazon UI appears (untested, see above), or run `tools/disable-revive.sh` once
SSH is reachable.

### What has been tested

| Check | Result |
|-------|--------|
| Unit and integration tests on the computer (all crates, supervisor included) | Pass |
| Today page, fonts, time zone, battery and Wi-Fi on the Kindle | Works |
| Keys Up, Select, Back, page-next on the Kindle | Works |
| Tab switching with partial refresh on the Kindle | Works |
| More, hold Select, back to the Amazon UI on the Kindle | Works |
| Boot check (`--boot-check`) on the Kindle | Works |
| Boot straight into Revive after a reboot (`shutdown -r now`) | Works (back in about 53 s, Today page, "session start" logged) |
| Read tab to KOReader, exit, back to the Today page | Works (twice) |
| More, hold Select: Amazon UI for this boot only; after a reboot Revive is back | Works |
| Crash fallback with a fake crashing `home` | Works: 3 exits in 2 s, then "home kept crashing", Amazon UI starts, flag removed, e-ink override reset |
| Hold Back at boot gives the Amazon UI | **Not tested on the device** (logic covered by tests on the computer) |
| No full-screen flash on tab moves, tab-bar highlight cleared, darker text | Works |
| Real clearing refresh on start and every 8th update | **Not confirmed on the device yet** |

Revive is currently enabled on the author's Kindle (verified 11 Dec 2026).
There is no sleep handling yet (planned for the next plans), so do not leave it
unattended for long.

### Next

1. **Calendar, Tasks and an on-screen keyboard.**
2. **Power:** sleep and wake, sleep screens, weather, clock sync.
3. **Books, Settings, plugins in the More tab, and an installer.**

# Revive v1 (recovered from the binaries)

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

The file lives at `/var/local/revive/settings.toml`. That directory does not
exist on the device today, so Revive would run on the defaults compiled into
the binaries. The default values themselves have not been extracted yet.

## Boot hook on the root filesystem

Two scripts, recovered verbatim into [`rootfs/etc/init.d/`](../rootfs/etc/init.d):

| Script | rc5 slot | Job |
|--------|----------|-----|
| `revive-boot` | `S94`, just before `S95framework` | Decide Revive or Amazon for this boot through the `DONT_START_FRAMEWORK` flag |
| `revive-session` | `S97`, after `S96boot_finished` | `start`: launch the supervisor if the flag exists. `stop`: kill it and its children, and restore e-ink defaults (`override_upd_mode=0`, `skip_buffers_equal=1`) |

So Revive **does not modify Amazon's files**. It reuses the official
`DONT_START_FRAMEWORK` switch, which makes switching back to Amazon safe and
reversible.

## Last known state

From [`evidence/logs/session.log`](../evidence/logs/session.log): the session
started, every power action was skipped because KOReader was in front, and
then the user held Select, which disabled Revive and started the stock UI.
Confirmed over SSH on 6 Dec: `/var/local/revive` does not exist and there is
no `DONT_START_FRAMEWORK` file. **Revive was disabled at that time.** (Revive v2 was enabled briefly on 10 Dec and switched off again for the night; see above.)

## Reproducing this analysis

See [reverse-engineering.md](reverse-engineering.md).
