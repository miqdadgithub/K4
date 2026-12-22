<p align="center">
  <img src="docs/images/hero.png" alt="Three Kindle 4 readers running Revive: the cover view, the home page and the calendar" width="100%">
</p>

# Revive: a new home screen for the Kindle 4

On 20 May 2026 Amazon [ended support](https://techcrunch.com/2026/04/08/amazon-to-end-support-for-older-kindle-devices-2012/)
for every Kindle released in 2012 or earlier. A **Kindle 4** can no longer buy,
borrow or download books, and after a factory reset it cannot be registered
again. The hardware is still fine: a sharp e-ink screen, real buttons and a
small Linux computer.

Revive replaces the home screen of that Kindle with one made for reading and
for planning your day. It is written from scratch in Rust, needs no account,
and leaves Amazon's files as they are, so you can always go back.

Revive was made with **[Claude](https://claude.com/claude-code)** and
**[REA](https://github.com/morluto/rea)**. [How it was made](#how-it-was-made)
says who did what.

**Looking for people to help.** Revive runs on one Kindle 4 today, and it needs
testers and more apps. See [Take part](#take-part).

## A look around

| Home | Books | Calendar |
|:---:|:---:|:---:|
| <img src="docs/images/home.png" alt="Home: clock, weather, the current book, today's events and tasks" width="260"> | <img src="docs/images/covers.png" alt="Books shown as covers, with folders" width="260"> | <img src="docs/images/calendar.png" alt="Calendar: a month and the plan for one day" width="260"> |
| The time, the weather, the book you are reading, and what is next | Your folders and books, as covers or as a list | A month, and the plan for the chosen day |

| Tasks | Repeating events | Writing |
|:---:|:---:|:---:|
| <img src="docs/images/tasks.png" alt="Tasks with due dates" width="260"> | <img src="docs/images/event.png" alt="Editing an event that repeats every Monday and Wednesday" width="260"> | <img src="docs/images/keyboard.png" alt="On-screen keyboard while editing a task" width="260"> |
| Due dates, overdue marks and a list of what is done | Daily, weekly on chosen days, monthly or yearly | An on-screen keyboard for the five-way pad |

| Book list | Settings | Asleep |
|:---:|:---:|:---:|
| <img src="docs/images/book-list.png" alt="Books shown as a list with reading progress" width="260"> | <img src="docs/images/settings.png" alt="Settings" width="260"> | <img src="docs/images/sleep.png" alt="Sleep screen with a wallpaper" width="260"> |
| Reading progress next to each book | Name, language, font, place, Wi-Fi, clock | A different wallpaper every day |

| Blueprint | Blueprint with CSS | Pixel font |
|:---:|:---:|:---:|
| <img src="docs/images/blueprint.png" alt="A Markdown file as a white-on-black technical drawing with boxes to tick" width="260"> | <img src="docs/images/blueprint-css.png" alt="A Markdown file with CSS: a title box, cards and a floor plan" width="260"> | <img src="docs/images/font-geist-pixel.png" alt="Home in the Geist Pixel font" width="260"> |
| A Markdown file as a technical drawing. Boxes can be ticked | HTML and CSS in the file are laid out | One of four fonts |

| Chess | Arabic | Japanese |
|:---:|:---:|:---:|
| <img src="docs/images/chess.png" alt="A chess board drawn like a technical drawing; dots show where the picked-up bishop can go" width="260"> | <img src="docs/images/arabic.png" alt="Home in Arabic, from right to left" width="260"> | <img src="docs/images/japanese.png" alt="Home in Japanese" width="260"> |
| Against the Kindle or a friend | From right to left | Letters from the fonts of KOReader |

Revive's own drawing code made these screens on a computer, with sample data and
made-up book covers. The Kindle shows the same thing. The Kindle around the
screens in the title picture is a drawing.

## What it can do

**Reading**

- Opens EPUB, PDF and other books in [KOReader](https://koreader.rocks), the
  open-source reader. Close the book and you are back where you were.
- Shows real covers: the cover inside an EPUB, or the first page of a PDF.
- Makes book text darker, including scanned PDFs, which look pale on this screen.

**Blueprints**

- Markdown files (`.md`) open as technical drawings: a frame, a faint grid, and a title
  block with the project, the file, what is done and the sheet number. Black on white, or
  white on black.
- **Select** ticks a box and saves it in the file. The file opens again on the sheet you left.
- HTML and CSS in the file are laid out: boxes, columns, tables, variables, and colours as
  greys. The menu shows the code instead. JavaScript does not run.
- Put the files in any folder under `documents`. Two samples come with Revive.
  [What is supported](docs/revive.md#blueprints)

**Chess**

- Play against the Kindle, as White or Black, on one of four levels, or with a friend on the
  same Kindle. Hint, take back and turn the board are in the menu.
- 3,000 puzzles from [Lichess](https://lichess.org), 750 for each level, from easy to hard.
  They need no internet.
- The arrows jump between the pieces that can move, then between the squares they can go to.
- The game is saved after every move, as a PGN file that any chess program opens. A line on
  the home page says when a game is waiting.
- It is in Settings → Apps. [More about it](docs/revive.md#chess)

**Planning**

- Calendar and tasks live in two standard `.ics` files. You can copy them from
  and to a computer or phone.
- Calendars exported from Google, Apple or Outlook show up next to your own. Put
  the `.ics` file in `revive/data/calendars`.
- The home page shows what is due today, and you can tick tasks off there.
- A repeating event can be changed or deleted for a single day.

**Everyday use**

- Fast for a 2011 device: the home page is ready in about 32 milliseconds, and
  buttons react when you press them. The rest of the wait is the e-ink panel.
- Books open in about 3 seconds.
- Dark text without a black flash on every key press.
- Eight languages: English, Italian, French, German, Spanish, Arabic, Japanese and Chinese.
  KOReader starts in the same one. The translations were made by a machine;
  [corrections are welcome](CONTRIBUTING.md#correct-or-add-a-language).
- Four fonts: Noto Sans, Noto Serif, and the pixel fonts Geist Pixel and
  Departure Mono.
- Its own picture at a restart and while Revive starts. Amazon's tree still shows for the
  first 12 seconds; [one more step](docs/revive.md#the-first-picture) replaces it too.
- Sleeps with the power switch and wakes where you left off.
- Starts about 24 seconds after the system does, with the
  [faster-restart setting](docs/revive.md#build-and-install-from-source).

**Privacy**

- No account and no tracking. Revive itself uses the internet only for the weather:
  [Open-Meteo](https://open-meteo.com) for the forecast, and
  [ip-api.com](https://ip-api.com) to guess your town. Type your town in
  Settings and the second one is not used.
- Remote access (SSH) is off until you switch it on, and never takes a password.
- Amazon's web reader, browser, download and "phone home" programs are stopped
  while Revive runs.

## The buttons

| Button | What it does |
|---|---|
| **Left / Right** | Change tab, or change a value |
| **Up / Down** | Move through a list. Hold to keep moving |
| **Select** (middle of the pad) | Open, tick or confirm |
| **Menu** | What you can do here: new, edit, delete, sort |
| **Page buttons** | One page or one month further |
| **Back** | One step back |
| **Home** | Back to the home page |
| **Power switch** | Sleep and wake |

## What you need

- A **Kindle 4 without touch** (2011 or 2012), firmware 4.1.x.
- It must already be **jailbroken**, with **KUAL** and **MRInstaller**. This
  project does not explain or host a jailbreak. The Kindle Developer's Corner on
  the [MobileRead forums](https://www.mobileread.com/forums/) is the place for that.
- **[KOReader](https://koreader.rocks)** on the Kindle, to read books.

Other Kindle models are not supported: Revive is built for this screen size and
these buttons.

## Install

1. Download `revive-k4.zip` from the
   [latest release](https://github.com/miqdadgithub/K4/releases/latest) and unpack it.
2. Connect the Kindle with the cable and copy the folders `extensions` and `revive`
   onto its drive. If the computer asks, merge the folders.
3. Eject the drive and unplug the cable.
4. On the Kindle open **KUAL → Revive → Install or update**.
5. Restart: **Menu → Settings → Menu → Restart**.

The installer checks that this is a Kindle 4 and that every file arrived whole. It
adds two start-up scripts of its own and changes no Amazon file. For an update, first
go to **Settings → Advanced → Start the Amazon interface**, then do the same steps.
Your calendar, tasks and settings stay.

To build it yourself, see [docs/revive.md](docs/revive.md#build-and-install-from-source).

## Going back to Amazon's screen

| How | What happens |
|---|---|
| **Settings → Advanced → Start the Amazon interface**, hold **Select** | Amazon's screen until the next restart |
| **Settings → Advanced → Disable Revive**, hold **Select** | Amazon's screen from the next restart on |
| **KUAL → Revive → Switch off** or **Remove**, on Amazon's screen | The same. Remove also takes the start-up scripts away |
| Nothing, it is automatic | If Revive crashes three times within two minutes, Amazon's screen starts |
| Hold **Back** while the Kindle starts | Amazon's screen this once. **Not tested on a device yet** |

## How it works

The Kindle's own start-up has a switch that skips Amazon's home screen. Revive
uses that switch and draws its own screen instead. Amazon's services for power,
Wi-Fi and battery keep running underneath.

```mermaid
flowchart TB
    subgraph revive["Revive (this project)"]
        HOME["home<br/>Home, Books, Calendar,<br/>Tasks, Settings"]
        SES["revive-session<br/>starts home, restarts it when it crashes or hangs"]
    end
    subgraph community["Community software (installed separately)"]
        KO["KOReader"]
        USBN["USBNetwork (SSH)"]
    end
    subgraph stock["Original Kindle system (unchanged)"]
        FW["Amazon's home screen"]
        SVC["power, Wi-Fi and battery services"]
        K["Linux and the e-ink driver"]
    end
    SES --> HOME
    SES -- "opens a book" --> KO
    SES -- "goes back" --> FW
    HOME -- "battery, Wi-Fi" --> SVC
    HOME -- "draws the screen" --> K
```

The home screen is one program of 2.6 MB with no other libraries to install.
[docs/revive.md](docs/revive.md) explains the start-up, the e-ink modes and the
code.

## How it was made

| Who | What |
|---|---|
| **The author** | Decides what Revive should do, chooses the design and tests it on a real Kindle 4 |
| **[Claude](https://claude.com/claude-code)**, the AI assistant by Anthropic | Wrote the code, the tests, the documentation and the pictures, in Claude Code. Commits made with it name it as co-author |
| **[REA](https://github.com/morluto/rea)** (Reverse Engineer Anything) with [Ghidra](https://ghidra-sre.org) | Read the two compiled programs of the first Revive after its source code was lost, so that the new version could keep their behaviour. [The steps](docs/reverse-engineering.md) |

## Questions

**Do I lose my books?** No. Revive reads the same `documents` folder and does not
move or change your books. It does not open books with Amazon's copy protection.

**How do I add books?** The USB cable only charges while Revive runs. To use the
Kindle as a USB drive, choose **Settings → Advanced → Start the Amazon interface**
first, then copy the books into `documents`. With Remote access on, `scp` to
`/mnt/us/documents/` works too.

**Can it break my Kindle?** Revive changes none of Amazon's files, and it adds
two start-up scripts of its own. It has run on one Kindle 4 so far, so use it at
your own risk and keep a copy of what matters to you.

**Does it show Arabic?** Yes. The whole home screen can be in Arabic, from right to left, and
Arabic books open in KOReader. The on-screen keyboard types Latin letters
only, so an Arabic event comes from a calendar file.

## Take part

You do not need a Kindle to help. The screens can be drawn on a computer:

```bash
cd revive
cargo test --workspace
cargo run -p revive-preview -- --screen today --out today.png
```

What would help most:

| Job | Kindle needed? |
|---|---|
| Try Revive on your Kindle 4 and report what happens | Yes |
| Correct a translation, or add your language | No |
| An Arabic on-screen keyboard | No |
| Small apps: a dictionary, notes, sudoku, or your own idea | No |
| Measuring how long the battery lasts asleep | Yes |

Found a bug or have an idea? [Open an issue](https://github.com/miqdadgithub/K4/issues).
Want to write code? [CONTRIBUTING.md](CONTRIBUTING.md) has the steps and the few
rules.

## Status

Home, Books, Calendar, Tasks, Settings, weather, sleep and the ways back work,
with 550 automated tests. [docs/status.md](docs/status.md) lists what was
checked on a real Kindle, what was not, and the known problems.

| Date | Done |
|---|---|
| 10 Dec 2026 | Home page, start-up into Revive, ways back, KOReader |
| 13 Dec 2026 | Calendar, tasks, keyboard, `.ics` files |
| 22 Dec 2026 | Settings, weather, folders and covers, sleep, PDF covers, darker books, faster drawing and restart |
| 22 Dec 2026 | Installer, own start-up picture, calendars from Google, Apple and Outlook, Arabic, time zones, Remote access switch, books that open in 3 seconds, list of Wi-Fi networks |
| 22 Dec 2026 | Blueprints (Markdown with HTML and CSS), eight languages, four fonts |
| 22 Dec 2026 | Chess, with puzzles |
| **Next** | Other small apps, then other calendars. See the [roadmap](docs/roadmap.md) |

## Documentation

| Page | What is in it |
|---|---|
| [Revive](docs/revive.md) | How it is built, installed and started, e-ink notes, tests |
| [Roadmap](docs/roadmap.md) | What comes next, and the rules for new features |
| [Status](docs/status.md) | What works, what is not tested, known problems |
| [Connecting](docs/connecting.md) | SSH over Wi-Fi, USB modes |
| [Architecture](docs/architecture.md) | The Kindle 4 hardware and its start-up |
| [Kindle Companion](docs/kindle-companion.md) | The KOReader plugin: notebook, book picker, darker text |
| [Power experiments](docs/power-experiments.md) | Sleep and wake measurements |
| [Reverse engineering](docs/reverse-engineering.md) | How the lost first version of Revive was studied |
| [Design and plans](docs/superpowers/) | The design document and the work plans |

```
revive/              the programs and libraries (Rust)
rootfs/etc/init.d/   the two start-up scripts
blueprints/          sample blueprints
installer/           what runs on the Kindle: KUAL menu, install, remove, system switches
tools/               build the download, install over SSH, tests
koreader/            the KOReader plugin (Lua) and its test
companion/           list and credits of wallpapers (pictures not included)
docs/                documentation and pictures
```

## Licence and credit

**You are free to use, change, share and even sell Revive. You don't need to ask.**
Just keep the copyright line and the licence text in your copy.

© 2026 **Almiqdad H. G. A Yahya**, [MIT License](LICENSE). It covers the code, the
documentation and the pictures.

A few parts come from others and keep their own licences:

| Part | In this repository? | Licence |
|---|---|---|
| Fonts **Noto Sans**, **Noto Serif**, **Noto Sans Mono**, **Noto Sans Arabic** and **Noto Sans Symbols 2** (the chess pieces), © The Noto Project Authors | Yes, [cut down](revive/crates/ink-ui/fonts/SOURCES.txt) to the letters Revive shows | [SIL Open Font License 1.1](revive/crates/ink-ui/fonts/OFL.txt) |
| Fonts **[Geist Pixel](https://github.com/vercel/geist-pixel-font)** by Vercel and **[Departure Mono](https://github.com/rektdeckard/departure-mono)** by Helena Zhang | Yes, cut down | SIL Open Font License 1.1 |
| Rust libraries, such as **ttf-parser**, which reads the fonts, **pulldown-cmark**, which reads Markdown, and **[cozy-chess](https://github.com/analog-hors/cozy-chess)**, which knows the rules of chess | No, downloaded when you build. [Full list](revive/Cargo.lock); the download carries their licence texts | MIT, Apache 2.0, Zlib and similar free licences |
| **[KOReader](https://koreader.rocks)**, which opens the books and draws PDF covers | No, installed separately | AGPL 3.0 |
| Chess puzzles by **[Lichess](https://database.lichess.org/#puzzles)** and its players | Yes, [3,000 of 6 million](revive/crates/revive-chess/puzzles.txt) | CC0 (free of rights) |
| Weather data by **[Open-Meteo.com](https://open-meteo.com)** | No, fetched by the Kindle | [CC BY 4.0](https://open-meteo.com/en/licence); the free service is for non-commercial use |
| Town lookup by **[ip-api.com](https://ip-api.com)** | No, fetched by the Kindle | The free service is for non-commercial use |
| Wallpapers | No, only a [list with credits](companion/SOURCES-AND-CREDITS.txt) | Each artist's own |

If you sell something based on Revive, you need your own plan with the two weather
services.

Thank you also to:

- The [MobileRead](https://www.mobileread.com/forums/) community, among them
  NiLuJe and twobob, for KUAL, MRInstaller and USBNetwork.
- [Inkwell](https://github.com/pragyaangaur/inkwell) by Pragyaan Gaur, for the idea of how the
  weaker chess levels make their mistakes. The code is our own.
- [REA](https://github.com/morluto/rea) and Ghidra, which made it possible to
  study the lost first version.

Revive is an independent project. It is not affiliated with, endorsed by or
supported by Amazon, Anthropic or the makers of the tools above. Kindle is a
trademark of Amazon.com, Inc. This repository contains no Amazon software,
firmware, fonts or books.
