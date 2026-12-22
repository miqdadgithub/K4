# Status: what works, what is not tested yet, what is next

Last updated: **22 Dec 2026**, after Plan 3 (Settings, sleep, weather, books) and the
fixes from the review that followed it.

## Works ✅

| Part | Notes |
|------|-------|
| Boot into Revive | Two small start-up scripts that use the Kindle's own `DONT_START_FRAMEWORK` switch ([`rootfs/etc/init.d`](../rootfs/etc/init.d)). Verified on a Kindle 4 |
| Ways back to the Amazon UI | Settings → Advanced (this boot, or for good), KUAL → Revive (permanent), automatic fallback after repeated crashes. Verified on a Kindle 4 |
| Today page | Clock, date, greeting, Wi-Fi, battery, TODAY card with today's events and due tasks |
| Books → KOReader → back to the same place | List and cover view, folders, progress. Verified on a Kindle 4 |
| Covers | An EPUB's own cover, or a PDF's first page drawn by KOReader ([details](revive.md#book-covers)). Verified on a Kindle 4 |
| Darker text in books | EPUBs and scanned PDFs, also for books opened before; a value you choose yourself stays. Verified on a Kindle 4 |
| Speed | Home page drawn in 32 ms (was 63), Books in 10 ms (was 24). Restart to the home page 23.5 s (was 42) with the [faster-restart setting](revive.md#build-and-install-from-source) |
| Book opening | 2.3 to 3.5 s to the first page (was 6.4 to 9.3), because KOReader waits, loaded ([how](revive.md#how-a-book-opens-so-fast)). Verified on a Kindle 4 |
| Settings | Name, location, Wi-Fi with a list of networks, text darkness, clock, restart, turn off. Verified on a Kindle 4 |
| Weather | Open-Meteo, location guessed from the internet connection. Verified on a Kindle 4 |
| Blueprints | Markdown with HTML and CSS on full-screen sheets ([doc](revive.md#blueprints)). Tests and drawn screens on the computer |
| Chess | Against the Kindle on four levels, or with a friend, and 3,000 puzzles ([doc](revive.md#chess)). Played, slept and restarted on a Kindle 4 |
| Languages and fonts | Eight languages, four fonts ([doc](revive.md#languages-and-fonts)). Tests and drawn screens on the computer |
| Sleep and wake | The power switch shows a wallpaper; Revive redraws on wake, also with the USB cable connected and inside a book. Verified on a Kindle 4 with short sleeps |
| Calendar | Month view, day agenda, repeating events (daily, weekly on chosen days, monthly, yearly, end date, "this event only") |
| Tasks | Due dates, overdue marking, tick off, edit, delete |
| On-screen keyboard | Driven with the 5-way pad |
| Calendar files | Standard `.ics` in `/mnt/us/revive/data/`; unknown content is kept; saves are atomic with a `.bak` copy; outside changes are reloaded |
| E-ink | Greyscale updates without flashing (mode 2), clearing refresh at start, after KOReader and every 8th update (mode 3). Dark text without flashing verified on a Kindle 4 ([details](revive.md#e-ink-notes-update-modes)) |
| Tests on the computer | All crates, including the supervisor and the calendar code |
| Installing over SSH, own picture at a restart, Remote access, stopping Amazon's background programs, restart after a hang | Verified on a Kindle 4 ([what Revive changes](revive.md#what-revive-changes-on-the-kindle)) |
| Blueprints, languages and fonts: speed and memory; our picture during the start | Measured on a Kindle 4 ([numbers](revive.md)) |
| Kindle Companion (KOReader plugin) | Works ([doc](kindle-companion.md)) |
| SSH over Wi-Fi (USBNetwork) | Recommended way to install and develop ([doc](connecting.md)) |

## Not yet verified on a device 🟡

| Part | Notes |
|------|-------|
| Plan 2 walk-through on the Kindle | Adding, editing and ticking events and tasks with the 5-way pad. Covered by tests on the computer; the full walk-through on a device is still to do |
| Long sleep | Sleeping for hours and the battery use while asleep are not measured |
| Amazon's first picture back after Switch off or Remove | Replacing it works on a Kindle 4 ([doc](revive.md#the-first-picture)); the way back is only tested on the computer |
| Installer from the KUAL menu | The same script works over SSH on a Kindle 4; the menu itself is only tested on the computer. Reports are very welcome |
| Changing to a new Wi-Fi network | The list and reconnecting work on a Kindle 4; typing a new password was only tested on the computer |
| How strong the chess levels are for people | Only measured against each other |
| Arabic, calendars from other programs, time zones | Tests and drawn screens on the computer |
| USB drive after returning to the Amazon UI | Revive switches the USB drive off while it runs and on again when it hands over. The switch was tested, the full return was not |
| Hold Back at boot | Should give the Amazon UI for that boot. Logic covered by tests only |
| RTC self-wake | Resume after a timer works through `powerd`, but a timer wake alone (no USB attached) has not been proven, and the drain while asleep is not measured ([doc](power-experiments.md)) |

## Known issues 🔴

| # | Issue | Priority |
|---|-------|----------|
| 1 | If the TODAY card becomes empty at midnight while it has the focus, the next Down or Select press is ignored | Low. Press again |
| 2 | USB-cable networking carries no traffic (`usb0` is up but no packets cross the cable) | Low. SSH over Wi-Fi replaces it ([doc](connecting.md#known-problem-usb-cable-networking)) |
| 3 | USB enumeration sometimes fails right after switching USB modes (`error -71`) | Low. Replug after about 10 s |
| 4 | The KUAL USBNetwork menu hides most options on the Kindle 4 (its menu conditions fail on firmware 4) | Edit `usbnet/etc/config` directly |
| 5 | The on-screen keyboard has no Arabic letters | Help wanted |
| 6 | The stock firmware turns Wi-Fi off when the Kindle sleeps, so SSH sessions drop | Wake the Kindle, or keep it awake while you work |

## Roadmap

The details are in [roadmap.md](roadmap.md).

```mermaid
flowchart LR
    P1["Plan 1 ✅<br/>foundation, boot,<br/>ways back"] --> P2["Plan 2 ✅<br/>Calendar, Tasks,<br/>keyboard, .ics"]
    P2 --> P3["Plan 3 ✅<br/>Settings, sleep,<br/>weather, books"]
    P3 --> FIX["Review fixes ✅<br/>darker books, PDF covers,<br/>speed, keys"]
    FIX --> P4["Second round ✅<br/>installer, start-up picture,<br/>calendars, Arabic,<br/>fast books, Wi-Fi list"]
    P4 --> P5["Third round ✅<br/>blueprints, languages,<br/>fonts"]
    P5 --> P6["Chess ✅<br/>with puzzles"]
    P6 --> P7["Next<br/>other apps,<br/>calendars"]
```
