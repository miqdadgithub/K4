# K4: giving the Kindle 4 a second life

Amazon has dropped support for the **Kindle 4 (non-touch, 2011/2012)**. It
still has a sharp e-ink screen, weeks of battery life and a real Linux system
inside. This project keeps it out of the landfill by building our own
open system on top of it: a clean home screen, a better reader, useful offline
apps, and nicer fonts and display handling. Everything is documented so that
other K4 owners can do the same.

> **Where we are:** the previous work survived on the device, but its source
> code was lost. This repo starts by **documenting exactly what is on the
> Kindle today**. Missing pieces are being recovered by reverse engineering with
> [REA](https://github.com/morluto/rea).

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
| ✅ Done | Jailbreak · KUAL · MRInstaller · USBNetwork · KOReader · Kindle Companion · sleep-screen collections · offline dictionary |
| 🟡 Needs work | Revive (source lost, binaries recovered, currently disabled) · sleep/wake scheduling · weather/calendar/tasks (only placeholders) |
| 🔴 Bugs | SSH over USB doesn't come up when started at boot · see [status](docs/status.md#bugs) |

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
evidence/logs/                logs recovered from the device
tools/                        helper scripts for the computer side
```

## Roadmap

1. ✅ Understand and document the current system
2. Restore reliable SSH access
3. Recover Revive as real source code in this repo
4. Fix the open bugs
5. Design: fonts, layout, refresh quality, settings screen
6. Apps: calendar, tasks, study, weather
7. One-step installer for other Kindle 4 owners

## Credits

KOReader, KUAL, MRInstaller and USBNetwork are the work of the MobileRead and
KOReader communities (NiLuJe, twobob and many others). Wallpaper credits are in
[`companion/SOURCES-AND-CREDITS.txt`](companion/SOURCES-AND-CREDITS.txt). Noto
Sans is © Google, under the SIL Open Font License 1.1.
