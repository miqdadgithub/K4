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

Revive needs a Kindle 4 that is already jailbroken, with KUAL and MRInstaller
installed. USBNetwork is only needed for remote access. This project does not describe or host a jailbreak;
see the [MobileRead forums](https://www.mobileread.com/forums/) for that.

## What it does

![Three Kindle 4 readers running Revive](images/hero.png)

- **Home**: a top bar with `REVIVE`, the weather, the clock, Wi-Fi and battery; a
  big clock, the date, a greeting with your name and the forecast; the book you
  are reading; and a **TODAY card** with today's events and the tasks that are
  due or overdue. You can tick a task off right on the card. Past events turn grey,
  and below them is the next one on another day.
- **Books**: `Recent`, your folders and your books, as a list or as covers, with
  the reading progress. Menu switches the view and the order. A book opens in
  KOReader; when you close it you are back at the same place.
- **Calendar**: a month grid (days with something planned have a dot) and the
  agenda of the chosen day. Press Menu for a new event.
- **Tasks**: open tasks first (overdue ones marked), done tasks below. Select
  ticks a task; Menu edits, deletes or adds one.
- **Event and task editor**: title, date, time, length, repeat, end; each
  value is changed with Left and Right, text with the on-screen keyboard.
- **Repeating events**: daily, weekly on chosen days, monthly or yearly, with
  an optional end date. Changing or deleting a single day of a series
  ("this event only") is supported.
- **On-screen keyboard**: letters, digits and punctuation, Shift and `?123`,
  driven with the 5-way pad. The page buttons type a space and delete, Menu is
  Done.
- **Settings**: name, language, font, location, temperature unit, Wi-Fi, clock, time zone, text
  darkness, how often the screen is fully refreshed, other apps, restart and turn off.
  Select on *Wi-Fi* lists the networks around; choose one and type its password. Networks
  that need a login page in a browser do not work.
  Under *Advanced*: back to the Amazon UI (hold Select) and
  [Remote access](#remote-access).
- **Weather** data by [Open-Meteo.com](https://open-meteo.com) (CC BY 4.0). The town is guessed from the internet connection
  (ip-api.com) or typed in Settings.
- **Sleep**: the power switch shows a wallpaper from `/mnt/us/revive/wallpapers`,
  a different one each day, and the next event. If you turn Wi-Fi off in Settings, it stays off after
  waking.
- **Keys** act when they are pressed; Up, Down and the page buttons repeat while
  held. Select waits for its release, because it also has a long press.
- **Time zone**: chosen in Settings from 154 cities. The first weather place sets it,
  and KOReader's clock follows it. Without a choice, `/mnt/us/revive/TZ` counts.
- **Buttons** mean the same everywhere: Select opens or ticks, Menu shows what can be
  done here, the page buttons go one page or month further, Back goes one step up.
  Black marks where the cursor is.

| Covers | Calendar | Editing an event | Keyboard |
|---|---|---|---|
| ![Covers](images/covers.png) | ![Calendar](images/calendar.png) | ![Editing an event](images/event.png) | ![Keyboard](images/keyboard.png) |

*These pictures are drawn on a computer by the `preview` tool with sample
data; it is used to check layouts without a Kindle.*

## Blueprints

Every `.md` file in `documents`, or in a folder there, is shown in Books and opens as a
technical drawing. The folder is the project. Two samples are in `documents/Blueprints`.

| Dark style | A file with CSS |
|---|---|
| ![Bird house](images/blueprint.png) | ![Reading corner](images/blueprint-css.png) |

| Button | What it does |
|---|---|
| Page buttons | Next or previous sheet |
| Up / Down | Next or previous box to tick, then the next sheet |
| Select | Tick the box; the file is saved at once, the old one stays as `.bak` |
| Left / Right | Previous or next heading |
| Menu | Contents, text size, style (paper or blueprint), result or code |
| Back | Close. The file opens on the same sheet the next time |

**Markdown:** headings, bold, italic (underlined), lists, boxes to tick, tables, quotes, code,
drawings made of letters, and PNG or JPEG pictures that are beside the file or in a folder
there. Files may have up to 2 MB.

**HTML and CSS:** `<style>` blocks, `class` and `style` attributes, and ` ```html ` and
` ```css ` snippets give their result.

| Works | Left out |
|---|---|
| Selectors by element, class, id, `>`, `:first-child`, `:last-child`, `:nth-child()` | `:hover`, `[attribute]`, `+`, `~`, `::before` |
| Variables (`var(--x)`), `@media` by width | `calc()`, animations |
| Colours and gradients, as one grey | Shadows, transparency, pictures as background |
| Borders, round corners, padding, margins, width, height | `position`, `float` |
| `display: flex` and `grid`, with gaps and shares | `rowspan` |
| Text size, bold, underlined, capitals, alignment, line height | Fonts of the file, except `monospace` |

JavaScript, SVG and Mermaid do not run. Text that would be too pale for this screen is made
darker. The code is in [`apps/home/src/blueprint`](../revive/apps/home/src/blueprint).

## Chess

**Settings → Apps → Chess**, or the line on the home page while a game is waiting.

| Playing | A puzzle | Starting |
|---|---|---|
| ![The board with a bishop picked up](images/chess.png) | ![A puzzle: Black to move](images/chess-puzzle.png) | ![The page with New game](images/chess-new.png) |

| Button | What it does |
|---|---|
| Arrows | To the next piece that can move; after picking one up, to the next square it can go to |
| Page buttons | Through all of them, one by one |
| Select | Pick up, put down |
| Back | Put the piece back, or leave. The game is saved |
| Menu | Hint, take back, turn the board, resign, new game, puzzles |

Dots mark where the piece can go, filled corners what it can take, and brackets the last move.

| Level | Looks ahead | One mistake costs it at most |
|---|---|---|
| Beginner | 1 half-move | 4.4 pawns |
| Easy | 2 half-moves | 3 pawns |
| Medium | 3 half-moves | 1.4 pawns |
| Hard | As far as it gets in 4 seconds, 7 to 12 half-moves on a Kindle 4 | 0.1 pawn |

All levels also follow every exchange of pieces to its end. In 440 test games on a computer
each level got 95 % of the points or more against the one below it. How strong they are
against people is not measured.

**Puzzles** are the last row of the page with New game, and in the menu during a game, which
waits meanwhile. Left and Right choose the level. The other side has just moved; you find the
best move, and the other side answers until the puzzle is solved. A wrong move goes back and
costs nothing. The menu has a hint, which picks up the right piece, and the whole answer.
Select goes on to the next one. A puzzle you leave in the middle comes again.

| Level | Rating on Lichess |
|---|---|
| Beginner | 614 to 1099 |
| Easy | 1100 to 1499 |
| Medium | 1500 to 1899 |
| Hard | 1900 to 2399 |

There are 750 for each level, from easy to hard, in
[`puzzles.txt`](../revive/crates/revive-chess/puzzles.txt), which is inside the program. They
come from the [free list of Lichess](https://database.lichess.org/#puzzles) (CC0).
[`pick-puzzles.py`](../revive/tools/pick-puzzles.py) chose the best liked ones that at least
1,000 people have tried. How many you have done is in `revive/data/chess-puzzles.txt`.

The game is `revive/data/chess.pgn`. A finished game stays there until the next one starts.
The Kindle thinks only on its turn; nothing runs when chess is closed. The code is in
[`crates/revive-chess`](../revive/crates/revive-chess) (the game and the thinking) and
[`apps/home/src/chess.rs`](../revive/apps/home/src/chess.rs) (the screen). The rules come from
[cozy-chess](https://github.com/analog-hors/cozy-chess).

## Languages and fonts

**Settings → Language** and **Settings → Font** change the whole home screen at once. KOReader
starts in the same language. In Arabic, Revive runs from right to left; KOReader's texts are
Arabic, but its own menus stay left to right until you choose Arabic in KOReader too.

Revive brings Latin and Arabic letters. Chinese, Japanese, Greek and Cyrillic letters come
from the fonts of the KOReader on the Kindle. The sources of the fonts are in
[`SOURCES.txt`](../revive/crates/ink-ui/fonts/SOURCES.txt).

## Your calendar and tasks

Events and tasks are kept in two standard iCalendar files on the Kindle's
user drive:

| File | Contents |
|---|---|
| `/mnt/us/revive/data/calendar.ics` | Events (`VEVENT`) |
| `/mnt/us/revive/data/tasks.ics` | Tasks (`VTODO`) |
| `/mnt/us/revive/data/calendars/*.ics` | Calendars from other programs. Revive only reads them |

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

**Calendars from Google, Apple or Outlook:** export the calendar as an `.ics` file and
put it in `calendars`. Its events appear on Home, in the Calendar and on the sleep
screen within a minute, moved to your time zone. They cannot be changed on the
Kindle. To update them, copy a newer file over the old one.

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

On the Kindle, `installer/system.sh` (as `revive/bin/system.sh`) switches the parts of
the Kindle's own system: the boot picture, SSH and Amazon's background programs.

## How a book opens so fast

KOReader needs 4 to 6 seconds to load itself before it looks at the book. So
`revive-session` loads it once while the home screen shows
([`ready.lua`](../koreader/plugins/kindlecompanion.koplugin/ready.lua)). It then waits,
asleep, without touching the screen or the buttons, until a book's path comes through the
pipe `/tmp/revive/next-book`. When you close the book, the next KOReader starts loading.

| Opening a book on a Kindle 4 | Before | Now |
|---|---|---|
| Scanned PDF, first page on the screen | 6.4 to 6.9 s (9.3 s right after a restart) | 2.3 to 3.5 s |
| Large EPUB (*Les Misérables*) | not measured | 2.5 s |
| A second book, right after closing the first | the same as above | 6.4 s |

Waiting costs about 12 MB of the 256 MB. If the waiting KOReader ends or is unusable (an
update to install, another time zone), Revive starts `koreader.sh` as before.

## How a boot works

Two small start-up scripts ([`rootfs/etc/init.d`](../rootfs/etc/init.d)) are
added to the Kindle's root filesystem: `revive-boot` (slot `S01` for the
picture, and slot `S94`, just before the Amazon UI starts) and
`revive-session` (slot `S97`). They use the switch
the Kindle's own start-up already honours: if the file
`/mnt/us/DONT_START_FRAMEWORK` exists, the Amazon UI is not started. No
Amazon file is changed there.

```mermaid
flowchart TB
    S01["S01 revive-boot<br/>our picture on the screen"] --> S94["S94 revive-boot<br/>runs revive-session --boot-check"] -->|"ENABLED exists<br/>and Back not held"| FLAG["create DONT_START_FRAMEWORK<br/>(Amazon UI is skipped)"]
    S94 -->|"not enabled,<br/>or Back held"| STOCK["Amazon UI starts as usual"]
    FLAG --> S97["S97 revive-session<br/>starts the supervisor"]
    S97 --> SES["revive-session<br/>(supervisor)"]
    SES -->|"starts"| HOME["home<br/>draws the Today page"]
    HOME -->|"writes next.json"| SES
    SES -->|"Open a book"| KO["KOReader<br/>(then back to home)"]
    SES -->|"Return to Amazon UI"| STOCK
    SES -->|"home crashed 3 times<br/>in 120 s"| STOCK
```

The supervisor (`revive-session`) does four jobs: the boot check, starting and
restarting `home`, handling hand-offs (`home` asks for KOReader or for the
Amazon UI by writing `/tmp/revive/next.json`), and falling back to the Amazon
UI if `home` keeps crashing. A `home` that hangs for 90 seconds is ended by a
timer of its own and counts as a crash. It writes its log to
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
- After you switch tabs, the tab-bar strip is flashed once to clear the ghost of
  the old highlighted tab. The driver blocks for about 0.6 s during a flash, so
  `home` waits until no key was pressed for half a second. After any flash it
  keeps reading the keys while the panel settles (0.4 s).
- Before a hand-off, `home` draws a short card ("Opening KOReader…" or
  "Starting the Amazon UI…") so the screen does not look frozen.

This is documentation of the driver's behaviour only; Revive does not ship a
driver or change the kernel.

## What Revive changes on the Kindle

| What | Where | How it goes back |
|---|---|---|
| Two start-up scripts and their links | `/etc/init.d/revive-*`, `/etc/rc5.d/S*revive-*` | KUAL → Revive → Remove |
| Picture at a restart and while the Kindle starts | The link `/var/local/eink/images` points to a folder of ours. All pictures except `reboot.png` and `splash.png` in it are links to Amazon's | By itself at the first start without Revive |
| Amazon's drawing command `eips` | For about 5 seconds of each start an empty program stands in front of it (a mount), otherwise Amazon's "not starting framework" covers our picture | By itself when Revive appears |
| Only if you ask for it: the [first picture](#the-first-picture) | Two pictures in the Kindle's small start area | KUAL → Revive → Switch off, or Remove |
| Amazon's web reader, browser, download and "phone home" programs | Stopped after each start, 26 MB of memory | By itself when the Amazon UI starts |
| USB drive | Off while Revive runs | By itself when the Amazon UI starts |

For a boot picture of your own, replace `revive/screens/splash.png` on the Kindle's
drive (600 × 800, grey PNG). It shows from the second start on. Leave the strip between
660 and 704 dots from the top empty and black: the Kindle's display driver draws its
progress bar there.

What the screen shows during a start, recorded on a Kindle 4:

| Seconds after the kernel starts | On the screen |
|---|---|
| until 12 | Amazon's tree, or our picture after the step below |
| 13 to 25 | [Our picture](../installer/splash.png), with the progress bar |
| from 25 | Revive |

### The first picture

The start program inside the kernel draws a picture before any script runs. It reads it
from a small area of the internal memory, which also holds the calibration of the display.
The installer leaves this area alone. To put our picture there, start the Amazon UI once
and choose **KUAL → Revive → Replace Amazon's first picture**, or over SSH:

```sh
sh /mnt/us/extensions/revive/revive.sh first-picture
```

This runs Amazon's own tool for that area, `/usr/bin/install_boot_images`. Amazon's
pictures stay on the Kindle, and **Switch off** and **Remove** put them back. After
changing `splash.png`, restart once and do this step again.

Tested on one Kindle 4 (22 Dec 2026): the two pictures were replaced, and the other
pictures and the calibration file were the same before and after. Putting Amazon's back is
only covered by tests on the computer.

## Remote access

SSH lets a computer on the same Wi-Fi control the Kindle. In **Settings → Advanced →
Remote access** it is off by default. When Revive starts with it off, it also ends the
SSH that USBNetwork may have started and closes the firewall for it.

Switched on, it takes only a key, never a password. It needs the USBNetwork add-on for
the SSH program itself, and your public key in `usbnet/etc/authorized_keys`
([connecting.md](connecting.md)). The Kindle makes its own identity key the first time, so
your computer asks once whether to trust it.

## Build and install from source

You need Rust with the `armv7-unknown-linux-musleabihf` target.

```
tools/package.sh                # build revive-k4.zip, the same as the download
tools/deploy.sh <ip>            # build, copy over Wi-Fi and run the installer (needs Remote access)
tools/deploy.sh <ip> --bin home # copy one program only
```

`deploy.sh` uses the key `~/.ssh/kindle_k4_ed25519`. The installer on the Kindle can also
be called over SSH: `sh /mnt/us/extensions/revive/revive.sh install`, `on`, `off` or
`remove`. It writes to `revive/logs/install.log`.

To restart the Kindle from SSH, use `shutdown -r now`. On this firmware
`/sbin/reboot` does nothing.

To restart about 20 seconds faster with USBNetwork installed, set
`K3_WIFI_SSHD_ONLY="true"` in `/mnt/us/usbnet/etc/config` (with `K3_WIFI="true"`).
Otherwise USBNetwork waits at every start for a USB network that is not there.

While Revive runs, the cable only charges the Kindle (and carries USBNetwork, if
you use it). `revive-session` turns the USB drive off (`useUsbForNetwork` 1 in
`com.lab126.volumd`): only the Amazon UI can hand the books to a computer, and
as long as a computer holds the drive, the power daemon ignores the power button
and the Kindle never sleeps. The drive is back when the Amazon UI starts.

Tests run on the computer with `cargo test` in `revive/`, and
`luajit koreader/tests/kindlecompanion_test.lua` and `ready_test.lua` for the KOReader plugin and
`sh tools/tests/installer_test.sh` for the installer, on a pretend Kindle. GitHub runs all
three for every change. A tag such as `v0.5.0` builds the download and makes a release.
Screens can be
drawn to PNG with the preview tool, for example
`cargo run -p revive-preview -- --screen calendar`.

## Book covers

The cover view shows an EPUB's own cover and the first page of a PDF. Revive has
no PDF library, so it asks the installed KOReader to draw that page (0.5 to 1.6
seconds on the Kindle, once per book, while no key is pressed). Covers are kept in
`/mnt/us/revive/cache/covers`.

## If something goes wrong

There are four ways back to the Amazon UI:

1. **Settings → Advanced.** Hold Select on *Start the Amazon interface* (until the
   next restart) or on *Disable Revive* (for good).
2. **KUAL → Revive → Switch off** or **Remove**, once the Amazon UI is there. Over SSH:
   `sh /mnt/us/extensions/revive/revive.sh off`.
3. **Automatic:** if `home` crashes three times within two minutes, the
   supervisor starts the Amazon UI by itself.
4. **Hold Back while the Kindle starts.** That boot uses the Amazon UI.
   **This has not been tested on a device yet**; only the logic is covered by
   tests on the computer. If you rely on it, hold Back from power-on until the
   Amazon UI appears.

If `home` hangs, it ends itself after 90 seconds and starts again.

## What has been tested

| Check | Result |
|-------|--------|
| Unit and integration tests on the computer (all crates, supervisor and installer included) | Pass |
| Today page, fonts, time zone, battery and Wi-Fi on the Kindle | Works |
| Keys and tab switching on the Kindle | Works |
| Boot straight into Revive after a restart | Works |
| Opening a book in KOReader, closing it, back to the same place | Works |
| Settings → Advanced: Amazon UI for this boot only; after a restart Revive is back | Works |
| Sleep and wake with the power button, on the home screen and inside a book, with the USB cable connected | Works (short sleeps) |
| Wi-Fi switched off in Settings stays off after sleep | Works |
| Covers of EPUBs and PDFs, darker text in EPUBs and scanned PDFs | Works |
| Crash fallback (a deliberately crashing `home`) | Works: Amazon UI starts, flag removed, e-ink defaults restored |
| Dark greyscale text without flashing (mode 2) | Works |
| Plan 2 on the Kindle: adding, editing and ticking events and tasks with the 5-way pad | **Not yet walked through on the device** (covered by tests on the computer) |
| Installing over SSH, stopping Amazon's programs, Remote access (key accepted, password refused) | Works |
| Restart of `home` after a hang | Works (the timer's signal was sent by hand) |
| List of Wi-Fi networks | Works. Changing to another network with a new password was only tested on the computer |
| A book KOReader cannot open | Works: back on the home screen with "Could not open this book" |
| Hold Back at boot gives the Amazon UI | **Not tested on a device** |
| Blueprints, languages, fonts: speed and memory | Measured on a Kindle 4 (22 Dec 2026): a small blueprint opens in 0.03 to 0.07 s, 100 KB in 0.12 s, 1 MB in 0.9 s; a page turn takes 0.01 to 0.05 s. The first screen takes 0.05 s, in Japanese 0.1 s, in Chinese 0.16 s |
| Chess: a game, sleep and restart during it, speed and memory | Works (22 Dec 2026): opens in 0.12 s; a cursor move takes 0.02 s of work; the three easier levels answer in under 0.3 s, Hard in 4 s; Home uses 4.4 MB at most while Hard thinks |
| Chess puzzles: opening one during a game, hint, answer, the next one, back to the game | Works (22 Dec 2026): a puzzle opens with 0.06 s of work, the next one with 0.07 s; Home uses 2.6 MB at most; the game that waits is unchanged |
| The KUAL menu entries, calendar files, time zones | **Not tested on a device yet** (covered by tests on the computer) |

## Known issues

- If the TODAY card becomes empty at midnight while it has the focus, the
  next Down or Select press is ignored. Press it again.
- Titles in a script that neither Revive nor KOReader has letters for are shown by their file name.
- The translations were made by a machine and not yet read by native speakers.
- The on-screen keyboard has no Arabic letters.

## History of the work

| Plan | Done | What |
|---|---|---|
| Plan 1: foundation | 10 Dec 2026 | Today page, tab bar, supervisor, boot into Revive, ways back, KOReader round trip, flash-free updates |
| Plan 2: Calendar and Tasks | 13 Dec 2026 | `revive-cal` (dates, repeats, iCalendar, safe stores), keyboard, list and form widgets, Tasks, Calendar, TODAY card, e-ink mode fix |
| Plan 3: settings, power, books | 22 Dec 2026 | Settings, weather, sleep and wake, Books with folders and covers, continue reading |
| Review fixes | 22 Dec 2026 | Darker text in books, PDF covers, faster drawing and restart, keys that act when pressed and repeat, sleep with the USB cable connected |
| Second review round | 22 Dec 2026 | Installer, boot picture, Remote access, one button rule, Arabic, calendar files, time zones, restart after a hang |
| Blueprints, languages, fonts | 22 Dec 2026 | Markdown with HTML and CSS as drawings, eight languages, four fonts, own text drawing (`ttf-parser`, `ab_glyph_rasterizer`) |
| Chess | 22 Dec 2026 | `revive-chess` (game, PGN file, four levels, 3,000 puzzles), board in the style of the blueprints |
| Next | | [Roadmap](roadmap.md) |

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
        INIT["/etc/init.d/revive-boot (rc5 S01: picture, S94)"] --> BC["revive-session --boot-check"]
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
| `revive-boot` | `S01` | Draw our start picture |
| `revive-boot` | `S94`, just before `S95framework` | Decide Revive or Amazon for this boot through the `DONT_START_FRAMEWORK` flag |
| `revive-session` | `S97`, after `S96boot_finished` | `start`: launch the supervisor if the flag exists. `stop`: kill it and its children, and restore e-ink defaults (`override_upd_mode=0`, `skip_buffers_equal=1`) |

So Revive **does not modify Amazon's files** on the root filesystem. It reuses the official
`DONT_START_FRAMEWORK` switch, which makes switching back to Amazon safe and
reversible.

## Reproducing this analysis

See [reverse-engineering.md](reverse-engineering.md).
