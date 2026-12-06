# Revive: our own home screen (reverse-engineered)

> **The source code of Revive was lost.** This page is rebuilt from the two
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
no `DONT_START_FRAMEWORK` file. **Revive is currently disabled.** The Kindle boots into the Amazon UI.

## Reproducing this analysis

See [reverse-engineering.md](reverse-engineering.md).
