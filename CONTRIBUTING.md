# Taking part in Revive

Thank you for helping an old Kindle stay useful. Bug reports, tests on your own
Kindle, ideas, questions and code are all welcome.

## Report a problem

[Open an issue](https://github.com/miqdadgithub/K4/issues) and tell us:

- what you did, what you expected and what happened,
- your firmware version,
- the last lines of `/mnt/us/revive/logs/session.log`, if Revive crashed or did
  not start. Read them before you post: they contain the file names of your books.

Tests that went well are useful too. Revive has run on one Kindle 4 so far, so
"it works on mine" is news.

## Change the code

You need [Rust](https://rustup.rs). A Kindle is only needed for the last check.

```bash
git clone https://github.com/miqdadgithub/K4.git
cd K4/revive
cargo test --workspace
```

See your change without a Kindle by drawing a screen to a picture:

```bash
cargo run -p revive-preview -- --screen today --out today.png
```

Run it without `--screen` to list the other screens. The KOReader plugin has its
own small test, run from the top folder with `luajit`:

```bash
luajit koreader/tests/kindlecompanion_test.lua
luajit koreader/tests/ready_test.lua
```

The installer has a test that runs on a pretend Kindle:

```bash
sh tools/tests/installer_test.sh
```

Looking for something to do? The [roadmap](docs/roadmap.md) says what comes next.

Then open a pull request. Say what changed and whether you tried it on a Kindle.
"Not tried on a Kindle" is fine; we can test it. For something big, open an issue
first, so nobody does work that cannot be used.

| Folder | What is in it |
|---|---|
| `revive/apps/home` | The screens |
| `revive/apps/session` | Starts `home`, opens KOReader, goes back to Amazon's screen |
| `revive/crates/ink-ui` | Drawing, fonts, lists, keyboard |
| `revive/crates/revive-cal` | Calendar, tasks, `.ics` files |
| `revive/crates/revive-chess` | Chess: the game and the Kindle's moves |
| `revive/crates/revive-core` | Settings, books, covers, weather |
| `revive/crates/k4-platform` | The Kindle's screen, buttons, Wi-Fi and battery |

## Correct or add a language

The words are in [`revive/crates/ink-ui/languages`](revive/crates/ink-ui/languages), one
file per language, one text per line:

```
Text size = Dimensione testo
```

The translations were made by a machine, so every correction by a native speaker helps.

- **Correct:** change the right side of the line. Keep `{1}` and `{2}`: Revive puts a name or
  a number there. Keep it short, because the screen is only 600 dots wide.
- **Add:** copy `en.txt`, write ` = ` and your words after each line, and add the language to
  the list at the top of [`lang.rs`](revive/crates/ink-ui/src/lang.rs). The notes in `en.txt`
  say where a text is used.
- **Check:** `cargo test -p ink-ui` finds missing lines. This draws a screen in the language:

```bash
cargo run -p revive-preview -- --screen settings --language it --out settings.png
```

## The rules

- **Leave Amazon's files alone.** Revive must never change or delete them on a
  Kindle. That is what makes going back possible.
  The one exception is the [first picture](docs/revive.md#the-first-picture): only when
  the owner asks for it, with Amazon's own tool, and with a way back.
- **Nothing that belongs to someone else.** No Amazon software, firmware or fonts,
  no jailbreak files, no copyrighted books, covers or wallpapers.
- **Never lose the owner's data.** Calendar and tasks are saved to a new file
  first, and the old one is kept as a backup.
- **Add a test** for logic that can break.
- **Keep it light.** The Kindle 4 has 256 MB of memory and an 800 MHz processor.

By sending a change you agree that it is published under the
[MIT License](LICENSE), like the rest of the project.
