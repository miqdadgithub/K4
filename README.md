# Revive: a new system for the Kindle 4

Amazon no longer supports the **Kindle 4 (non-touch, 2011/2012)**, but the
device still has a sharp e-ink screen, weeks of battery life and a real Linux
system inside. **Revive** gives it a new life: a new home screen and a set of
simple apps that you use with the 5-way pad, so the Kindle becomes a calm
little daily device instead of landfill.

- **Today page**: a big clock, the date, a greeting with your name, the
  weather, the book you are reading, and a TODAY card with today's events and
  the tasks that are due (tick them off right there).
- **Calendar**: month view and day agenda, with events that repeat daily,
  weekly on chosen days, monthly or yearly, with an end date and "this event
  only" changes.
- **Tasks**: a to-do list with due dates; overdue tasks are marked.
- **Books**: your folders and books as a list or as covers, with your reading
  progress. A book opens straight in [KOReader](https://koreader.rocks), the
  open-source reader; closing it brings you back to the same place.
- **Settings**: name, location, Wi-Fi, text darkness, clock, restart, turn off.
- **Weather**: free, no account; the location is guessed from your internet
  connection or typed in Settings.
- **Sleep screen**: the power switch shows a different wallpaper each day.
- **On-screen keyboard** you drive with the 5-way pad.
- **Standard files**: events and tasks are kept in ordinary iCalendar (`.ics`)
  files, so you can copy them to and from a computer or phone.
- **Calm e-ink**: greyscale updates without flashing on every key press.

| Today | Calendar | Tasks |
|---|---|---|
| ![Today page](docs/images/today.png) | ![Calendar](docs/images/calendar.png) | ![Tasks](docs/images/tasks.png) |

| Books | Covers | Settings |
|---|---|---|
| ![Books and folders](docs/images/books.png) | ![Cover view](docs/images/books-covers.png) | ![Settings](docs/images/settings.png) |

| Editing an event | Keyboard | On a real Kindle 4 |
|---|---|---|
| ![Editing a repeating event](docs/images/event-edit.png) | ![On-screen keyboard](docs/images/keyboard.png) | ![Today page captured from a Kindle 4](docs/images/revive-v2-today-device.png) |

All pictures but the last are drawn on a computer by Revive's own `preview`
tool with sample data; the last one is captured from a Kindle 4's screen.

> **Notice.** Revive is an independent project. It is not affiliated with,
> endorsed by or supported by Amazon. Kindle is a trademark of Amazon.com, Inc.
> Revive does not include or modify any Amazon software; it runs alongside the
> original system and you can always return to it. Use at your own risk.

## How it works

Revive does not replace or change Amazon's files. The Kindle's own start-up
already has a switch that skips the Amazon home screen; Revive uses that switch
and draws its own screen instead. Amazon's system services (power, Wi-Fi,
battery) keep running underneath. Turn Revive off and the Kindle starts exactly
as before.

```mermaid
flowchart TB
    subgraph revive["Revive (this project)"]
        HOME["home<br/>Today, Books, Calendar,<br/>Tasks, Settings"]
        SES["revive-session<br/>boot check, supervisor, crash fallback"]
    end
    subgraph community["Community software (installed separately)"]
        KO["KOReader"]
        USBN["USBNetwork (SSH)"]
        KUAL["KUAL · MRInstaller"]
    end
    subgraph stock["Original Kindle system (unchanged)"]
        FW["Amazon UI"]
        SVC["power, Wi-Fi and battery services"]
        K["Linux kernel · e-ink driver"]
    end
    SES --> HOME
    SES -- "opens a book" --> KO
    SES -- "return to Amazon UI" --> FW
    HOME -- "battery, Wi-Fi" --> SVC
    HOME -- "draws the screen" --> K
```

## What you need

- A **Kindle 4 non-touch** on firmware 4.1.x.
- The Kindle must already be **jailbroken**, with **KUAL**, **MRInstaller**
  and **USBNetwork** (SSH) installed. This project does not describe or host
  any jailbreak; the [MobileRead forums](https://www.mobileread.com/forums/)
  (Kindle Developer's Corner) are the place to learn about that.
- **KOReader** installed, if you want to read books.
- For now: a computer with Rust (target `armv7-unknown-linux-musleabihf`) and
  SSH access to the Kindle ([docs/connecting.md](docs/connecting.md)).

## Install

Today Revive is installed from a computer over SSH. A one-step MRInstaller
package is planned.

```
tools/deploy.sh <kindle-ip>          # build and copy the programs to /mnt/us/revive/bin
tools/enable-revive.sh <kindle-ip>   # turn Revive on (takes effect on the next boot)
```

The two small start-up scripts in [`rootfs/etc/init.d`](rootfs/etc/init.d)
must also be in place on the Kindle; see [docs/revive.md](docs/revive.md#build-install-enable-disable).
Then restart the Kindle (`shutdown -r now` over SSH).

To use your own calendar, copy `.ics` files to
`/mnt/us/revive/data/calendar.ics` and `/mnt/us/revive/data/tasks.ics`, over
SSH or by connecting the Kindle as a USB drive while the Amazon UI is running
(the files are in `revive/data/` on the drive).

## Going back to the Amazon UI

You can always go back:

| How | Effect |
|---|---|
| **Settings → Advanced → Start the Amazon interface**, hold **Select** | Amazon UI for this boot only |
| **Settings → Advanced → Disable Revive**, hold **Select** | Revive off from the next restart |
| `tools/disable-revive.sh <kindle-ip>` over SSH | Revive off for good (until you enable it again) |
| Automatic | If Revive crashes three times within two minutes, the Amazon UI starts by itself |
| **Hold Back** while the Kindle starts | Amazon UI for this boot. **Not yet tested on a device** |

## Status and roadmap

| | |
|---|---|
| ✅ Done | Plan 1, foundation: Today page, tab bar, safe boot into Revive, the ways back, KOReader round trip, flash-free e-ink updates |
| ✅ Done | Plan 2 (13 Dec 2026): Calendar with repeating events, Tasks, on-screen keyboard, TODAY card, `.ics` files |
| ✅ Done | Plan 3 (22 Dec 2026): Settings, weather, Books with folders and covers, continue reading, darker and faster text, sleep and wake |
| 🔜 Next | Darker text inside books, faster everywhere, an installer for other Kindle 4 owners |

Details: [docs/status.md](docs/status.md).

## Documentation

| Page | What's in it |
|------|--------------|
| [Revive](docs/revive.md) | What it does, how it is built, install, escape routes, e-ink notes, tests |
| [Status](docs/status.md) | What works, what is not tested yet, known issues |
| [Architecture](docs/architecture.md) | The Kindle 4 hardware, the layers, the boot sequence |
| [Connecting](docs/connecting.md) | USB drive vs USB network, SSH over Wi-Fi |
| [Kindle Companion](docs/kindle-companion.md) | A KOReader plugin: notebook, book picker, sleep screens |
| [Power experiments](docs/power-experiments.md) | Suspend, resume and timer-wake measurements |
| [Reverse engineering](docs/reverse-engineering.md) | How the lost first version of Revive was studied |
| [Design and plans](docs/superpowers/) | The design document and the implementation plans |

## Repository layout

```
revive/                       Revive source (Rust workspace)
rootfs/etc/init.d/            the two Revive start-up scripts
tools/                        deploy, enable and disable scripts, other helpers
koreader/plugins/
  kindlecompanion.koplugin/   Kindle Companion source (Lua)
companion/                    wallpaper manifest + credits (images not included)
docs/                         documentation, screenshots, design and plans
```

## Licence

© 2026 **Almiqdad H. G. A Yahya**, under the [MIT License](LICENSE). Use it,
change it and share it freely, as long as you **keep the copyright line and the
licence text**, so the credit stays with it.

Fonts and other parts by other people keep their own licences; see Credits.

## Credits

- **Noto Sans** font, © The Noto Project Authors, under the SIL Open Font
  License 1.1 (`revive/crates/ink-ui/fonts/OFL.txt`).
- **[KOReader](https://koreader.rocks)**, the reader Revive opens.
- **fontdue**, the Rust font rasteriser Revive uses.
- The **MobileRead community** (NiLuJe, twobob and many others), whose KUAL,
  MRInstaller and USBNetwork make projects like this possible.
- Wallpaper credits for Kindle Companion are in
  [`companion/SOURCES-AND-CREDITS.txt`](companion/SOURCES-AND-CREDITS.txt).
