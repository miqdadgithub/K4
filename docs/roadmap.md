# Roadmap

What comes next for Revive, in order. Reading stays the main thing: a new feature may not
make the books slower to open or harder to find.

## Rules for every new feature

1. **Five tabs, no more.** Home, Books, Calendar, Tasks, Settings. New apps go in
   Settings → Apps, or inside the tab they belong to.
2. **Nothing runs when it is closed.** Small apps are pages inside Home, like the blueprints
   and chess: they open at once, use Home's languages and fonts, and give their memory back
   when closed. Big ones are separate programs, and Home closes while they run.
   The one exception is KOReader, which waits, loaded, so books open fast (12 MB).
3. **Limits.** Home stays under 8 MB of memory and draws a screen in under 50 ms. An app
   opens in under 1 second. Each release measures this on a real Kindle 4.
4. **Five-way buttons first.** Every feature must work without a touch screen or keyboard.
5. **Works offline.** Wi-Fi only brings new data. Without it you see the last copy.

## Step 1: finish the base (done)

- Faster: books open sooner, unused Amazon programs stop after start.
- Safer: remote access is off until you switch it on, and accepts keys only.
- Same button, same meaning on every screen. Quicker typing.
- Arabic titles, joined and right to left.
- A list of Wi-Fi networks in Settings.
- Install from a ready download, without building anything.

## Step 2: Blueprints (done), languages, fonts

Markdown files open as technical drawings, with their HTML and CSS
([what is supported](revive.md#blueprints)). The home screen speaks eight languages and has
four fonts. Still open:

- One command on the computer that sends a file or a project folder over Wi-Fi.
- Mermaid flowcharts and SVG pictures.
- Links from one file to another.
- Translations read by native speakers.

## Step 3: apps

| App | Why it fits the Kindle 4 | Size of the work |
|---|---|---|
| Chess | **Done**: against the Kindle or a friend ([how it works](revive.md#chess)) | |
| Chess puzzles | A few thousand from [Lichess](https://database.lichess.org/#puzzles) (free of rights, CC0), easy to hard, offline | Small |
| Flashcards | Made from Markdown files (`question :: answer`), so study notes become cards. Shows hard cards more often | Small |
| Sudoku | Five-way friendly, no network | Small |
| Dashboard | Clock, weather, next events and tasks on one page that stays on, for a desk stand | Small |
| Read later | Articles saved on the computer or from a feed, turned into clean pages | Medium |

Not planned: a language model on the device, Doom, Minecraft or a web browser. The Kindle 4
has 256 MB of memory, one 800 MHz core and no touch screen. Inkwell does these well on the
Paperwhite 3 and 4.

## Step 4: other calendars

1. **Read only, first.** Paste a calendar's private iCal link into a file on the Kindle
   drive. Google, Apple and Outlook calendars have one. Revive downloads it after waking up
   and keeps the last copy. The link works like a password, so it stays on the Kindle and is
   never shown in full.
2. **Tasks.** Google's iCal link has no tasks in it. Nextcloud and other CalDAV servers do,
   and they accept an app password. That comes second.
3. **Two ways.** Google needs its own sign-in (OAuth) for changes. A small helper on the
   computer would hold that sign-in, so the Kindle never stores a Google account.

## How to help

Pick a line, open an issue to say you are on it, and read [CONTRIBUTING.md](../CONTRIBUTING.md).
Reports from other Kindle 4 devices help most.
