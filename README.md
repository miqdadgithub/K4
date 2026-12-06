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
> Next: rebuild Revive as source and make it the Kindle's main system.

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
| ✅ Done | Jailbreak · KUAL · MRInstaller · USBNetwork with **SSH over Wi-Fi** · KOReader · Kindle Companion · sleep screens · offline dictionary · Revive boot hook |
| 🟡 Needs work | Revive (binaries + boot scripts recovered, Rust source lost, currently disabled) · sleep/wake scheduling · weather/calendar/tasks (placeholders only) |
| 🔴 Bugs | USB-cable networking carries no traffic (low priority, Wi-Fi SSH replaces it) · see [status](docs/status.md#bugs) |

**Device:** Kindle 4 · firmware 4.1.4 · i.MX50 Cortex-A8 800 MHz with NEON · 256 MB RAM · 600×800 8-bit e-ink

Full details: **[docs/status.md](docs/status.md)**

## Documentation

| Page | What's in it |
|------|--------------|
| [Architecture](docs/architecture.md) | Layers, files on the device, boot sequence, history |
| [Revive](docs/revive.md) | Our home screen, reconstructed from its binaries |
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
prebuilt/revive/              recovered Revive binaries (ARM) + SHA256SUMS
rootfs/etc/init.d/            Revive boot scripts (installed on the root filesystem)
evidence/logs/                logs recovered from the device
tools/                        helper scripts for the computer side
```

## Roadmap

1. ✅ Understand and document the current system
2. ✅ Reliable access (root SSH over Wi-Fi)
3. Rebuild Revive as source code in this repo
4. Boot straight into Revive (Amazon UI off, always a safe way back)
5. Platform: fonts, e-ink refresh, power and sleep, settings screen
6. Apps as plugins: calendar, tasks, study, weather …
7. One-step installer for other Kindle 4 owners

## Credits

KOReader, KUAL, MRInstaller and USBNetwork are the work of the MobileRead and
KOReader communities (NiLuJe, twobob and many others). Wallpaper credits are in
[`companion/SOURCES-AND-CREDITS.txt`](companion/SOURCES-AND-CREDITS.txt). Noto
Sans is © Google, under the SIL Open Font License 1.1.
