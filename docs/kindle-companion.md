# Kindle Companion (KOReader plugin)

Source: [`koreader/plugins/kindlecompanion.koplugin`](../koreader/plugins/kindlecompanion.koplugin)
(288 lines of Lua, recovered intact from the device).

Kindle Companion works entirely offline and only acts from its own menu. It makes
no network calls and runs no background services. It adds one entry to
KOReader's main menu:

```mermaid
flowchart TD
    M["KOReader main menu"] --> KC["Kindle Companion"]
    KC --> S["Sleep-screen collection"]
    S --> S1["classic / cute / anime / mix folders"]
    S --> S2["Shuffle images"]
    S --> S3["Current book cover"]
    S --> S4["Reading progress"]
    KC --> N1["New reading note"]
    KC --> N2["Read my notebook"]
    KC --> R["Pick a book for me<br/>(random book from documents/Books)"]
    KC --> P["Reflection prompt<br/>(12 built-in questions)"]
    KC --> T["Reading tools<br/>(shortcuts into KOReader modules)"]
    KC --> H["Button shortcuts & help"]
```

## Files it uses on the Kindle

| Path | Purpose |
|------|---------|
| `/mnt/us/KindleCompanion/wallpapers/<theme>/` | Sleep-screen images (600×800, 8-bit grey) |
| `/mnt/us/documents/Books` | Library used by *Pick a book for me* |
| `/mnt/us/documents/Kindle Companion/reading-notes.txt` | Notebook (each note is timestamped and records the open book) |

## Wallpapers

The images are third-party art (Kira Grogg CC BY-NC-SA, Hokusai via mortenlein,
Octocat, fan art from r/koreader and dmellok/eink-screens), so they are **not**
stored in this repo. [`companion/art-manifest.json`](../companion/art-manifest.json)
lists every image with its source URL, credit, size and SHA-256, so the
collection can be downloaded again. Full credits are in
[`companion/SOURCES-AND-CREDITS.txt`](../companion/SOURCES-AND-CREDITS.txt).

The same pack also installed the offline **GCIDE** English dictionary (GPLv3+)
into KOReader.

## Status

Working. Ideas for later: a script that re-downloads the collection from the
manifest, and notes export.
