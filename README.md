# K4: giving the Kindle 4 a second life

Amazon has dropped support for the **Kindle 4 (non-touch, 2011/2012)**. It
still has a sharp e-ink screen, weeks of battery life and a real Linux system
inside. This project keeps it out of the landfill by building our own
open system on top of it: a clean home screen, a better reader, useful offline
apps, and nicer fonts and display handling. Everything is documented so that
other K4 owners can do the same.

> **Where we are:** the previous work survived on the device, but the Rust
> source of the home screen was lost. This repo **documents exactly what is on
> the Kindle today**, surveyed over USB and root SSH. Missing pieces were
> recovered by reverse engineering with [REA](https://github.com/morluto/rea).

## New: Revive v2 (10 Dec 2026)

Revive is now rebuilt from scratch as open Rust source in [`revive/`](revive).
The first version already runs on a real Kindle 4: a Today page with clock,
date, greeting, Wi-Fi and battery, a tab bar (Home, Read, Calendar, Tasks,
More), partial e-ink updates without flashing, and several ways back to the Amazon
UI (More, hold Select; `tools/disable-revive.sh` over SSH; an automatic
fallback after crashes). Holding Back while booting should also give the Amazon
UI, but that is **not tested on the device yet**. It starts in about 1.3 seconds.

![Revive v2 Today page, captured from a Kindle 4](docs/images/revive-v2-today-device.png)

Rebooting into Revive, Read to KOReader and back, and the crash fallback were
tested on a real Kindle 4 (11 Dec 2026).

**Not finished:** Revive does not manage sleep yet, so don't leave it enabled
unattended for long.
Details, build steps and escape routes: [docs/revive.md](docs/revive.md#revive-v2-new-source-code-10-dec-2026).

## The system at a glance

```mermaid
flowchart TB
    subgraph ours["Built for this project"]
        REV["Revive<br/>home screen + session manager<br/>(Rust, recovered binaries)"]
        KC["Kindle Companion<br/>KOReader plugin: notebook,<br/>book picker, sleep screens"]
    end
    subgraph community["Community software"]
        KO["KOReader"]
        KUAL["KUAL launcher"]
        USBN["USBNetwork (SSH)"]
    end
    subgraph amazon["Amazon firmware (unchanged)"]
        FW["framework · powerd · wifid · lipc"]
        K["Linux 2.6.31 kernel · e-ink driver"]
    end
    REV -- "Read" --> KO
    KC --> KO
    REV -- "power events, battery, Wi-Fi" --> FW
    REV -- "draws to /dev/fb0" --> K
    KUAL --> USBN & KO
    FW --> K
```

## Status

| | |
|---|---|
| ✅ Done | Jailbreak · KUAL · MRInstaller · USBNetwork with **SSH over Wi-Fi** · KOReader · Kindle Companion · sleep screens · offline dictionary · Revive boot hook · **Revive v2 foundation** (new source, Today page, flash-free refresh) |
| 🟡 Needs work | Revive v2: no sleep handling yet, hold Back at boot untested · calendar, tasks, weather (placeholders only) |
| 🔴 Bugs | USB-cable networking carries no traffic (low priority, Wi-Fi SSH replaces it) · see [status](docs/status.md#bugs) |

**Device:** Kindle 4 · firmware 4.1.4 · i.MX50 Cortex-A8 800 MHz with NEON · 256 MB RAM · 600×800 8-bit e-ink

Full details: **[docs/status.md](docs/status.md)**

## Documentation

| Page | What's in it |
|------|--------------|
| [Architecture](docs/architecture.md) | Layers, files on the device, boot sequence, history |
| [Revive](docs/revive.md) | Our home screen: the new v2 source, and v1 reconstructed from its binaries |
| [Kindle Companion](docs/kindle-companion.md) | The KOReader plugin (full source in this repo) |
| [Power experiments](docs/power-experiments.md) | Suspend, resume and RTC-wake measurements |
| [Connecting](docs/connecting.md) | USB drive vs USB network, SSH, known problems |
| [Reverse engineering](docs/reverse-engineering.md) | How the analysis was done with REA + Ghidra |

## Repository layout

```
docs/                         documentation and diagrams
koreader/plugins/
  kindlecompanion.koplugin/   Kindle Companion source (Lua)
companion/                    wallpaper manifest + credits (images not included)
revive/                       Revive v2 source (Rust workspace)
prebuilt/revive/              recovered Revive v1 binaries (ARM) + SHA256SUMS
rootfs/etc/init.d/            Revive boot scripts (installed on the root filesystem)
evidence/logs/                logs recovered from the device
tools/                        deploy, enable and disable scripts, other helpers
```

## Roadmap

1. ✅ Understand and document the current system
2. ✅ Reliable access (root SSH over Wi-Fi)
3. ✅ Rebuild Revive as source code in this repo (foundation done)
4. ✅ Boot straight into Revive (Amazon UI off, several ways back): reboot, KOReader round trip and crash fallback tested; hold Back at boot still untested
5. Platform: fonts, e-ink refresh, power and sleep, settings screen
6. Apps as plugins: calendar, tasks, study, weather …
7. One-step installer for other Kindle 4 owners

## Credits

KOReader, KUAL, MRInstaller and USBNetwork are the work of the MobileRead and
KOReader communities (NiLuJe, twobob and many others). Wallpaper credits are in
[`companion/SOURCES-AND-CREDITS.txt`](companion/SOURCES-AND-CREDITS.txt). Noto
Sans is © Google, under the SIL Open Font License 1.1.
