//! The books in the documents folder, with KOReader's reading progress from its sidecar
//! files (`<book without extension>.sdr/metadata.<ext>.lua`, written by its dump.lua).
use ink_ui::{fill, tr};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::fsutil::write_atomic;

/// File types listed, lower case. Not `txt`: the Kindle's own notes ("You are
/// Jailbroken.txt") would show up as books.
pub const BOOK_EXTENSIONS: [&str; 9] = ["md", "epub", "pdf", "mobi", "azw", "azw3", "fb2", "djvu", "cbz"];

/// Markdown files, which Revive shows itself, as blueprints.
pub fn is_blueprint(book: &Path) -> bool {
    book.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// From this far on a book counts as finished.
pub const DONE_AT: f32 = 0.995;

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub path: PathBuf,
    /// KOReader's title for it, or the file name.
    pub title: String,
    /// KOReader's first author for it.
    pub author: Option<String>,
    /// The extension as written.
    pub ext: String,
    /// 0..=1, the sidecar's `percent_finished`.
    pub percent: Option<f32>,
    /// When KOReader last saved the sidecar (Unix seconds): the last time it was read.
    pub last_opened: Option<u64>,
}

impl Book {
    /// `Title · Author`, or the title alone.
    pub fn label(&self) -> String {
        match &self.author {
            Some(a) => format!("{} · {a}", self.title),
            None => self.title.clone(),
        }
    }

    /// `42 %`, `done`, or `new` (never opened, or no progress saved).
    pub fn progress(&self) -> String {
        match self.percent {
            Some(p) if p >= DONE_AT => tr("done").into(),
            Some(p) => format!("{} %", (p * 100.0).round() as u32),
            None => tr("new").into(),
        }
    }
}

/// Where the Books tab is in the library, kept across a hand-off.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BooksPlace {
    /// The Recent list is shown (else `folder`).
    pub recent: bool,
    /// The folder shown, relative to the documents folder (empty: the top level).
    pub folder: String,
    /// The selected entry, relative to the documents folder (empty: the first row).
    pub selected: String,
}

/// One folder's listing: its folders by name, each with how many entries it holds, and
/// its own books sorted like `scan_books`.
#[derive(Debug, Default)]
pub struct Folder {
    pub folders: Vec<(String, usize)>,
    pub books: Vec<Book>,
}

/// Lists `dir` (see `entries` for what is left out). `title_ok` as for `scan_books`.
pub fn read_folder(dir: &Path, title_ok: impl Fn(&str) -> bool) -> Folder {
    let (names, files) = entries(dir);
    let mut folders: Vec<(String, usize)> = names
        .into_iter()
        .map(|n| {
            let (f, b) = entries(&dir.join(&n));
            (n, f.len() + b.len())
        })
        .collect();
    folders.sort_by_cached_key(|(n, _)| (n.to_lowercase(), n.clone()));
    let mut books: Vec<Book> = files.iter().map(|n| book(dir, n, &title_ok)).collect();
    sort_books(&mut books, false);
    Folder { folders, books }
}

/// Every book under `root`, folders inside it too: opened books first, most recently read
/// first, then the rest by title. `title_ok` says whether a title can be shown: if
/// KOReader's cannot, the file name is; if neither can, `Untitled (epub)`. Unreadable
/// folders and sidecars are skipped.
pub fn scan_books(root: &Path, title_ok: impl Fn(&str) -> bool) -> Vec<Book> {
    let mut books = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let (folders, files) = entries(&dir);
        dirs.extend(folders.iter().map(|n| dir.join(n)));
        books.extend(files.iter().map(|n| book(&dir, n, &title_ok)));
    }
    sort_books(&mut books, false);
    books
}

/// Opened books first, most recently read first, then by title; `by_title`: by title only.
pub fn sort_books(books: &mut [Book], by_title: bool) {
    books.sort_by_cached_key(|b| {
        let opened = if by_title { None } else { b.last_opened };
        (opened.is_none(), Reverse(opened), b.title.to_lowercase(), b.path.clone())
    });
}

/// The folder and book names in `dir`. Left out: hidden entries, `.sdr` folders, Amazon's
/// `dictionaries`, other files (KUAL's `.azw2` too), symlinks and names that are not UTF-8.
fn entries(dir: &Path) -> (Vec<String>, Vec<String>) {
    let (mut folders, mut books) = (Vec::new(), Vec::new());
    let Ok(read) = fs::read_dir(dir) else { return (folders, books) };
    for entry in read.flatten() {
        let (name, Ok(kind)) = (entry.file_name(), entry.file_type()) else { continue };
        let Some(name) = name.to_str().filter(|n| !n.starts_with('.')) else { continue };
        if kind.is_dir() && !name.ends_with(".sdr") && !name.eq_ignore_ascii_case("dictionaries") {
            folders.push(name.to_string());
        } else if kind.is_file() && name.rsplit_once('.').is_some_and(|(_, ext)| BOOK_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())) {
            books.push(name.to_string());
        }
    }
    (folders, books)
}

/// The book `name` (a book file name from `entries`) in `dir`.
fn book(dir: &Path, name: &str, title_ok: &impl Fn(&str) -> bool) -> Book {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let path = dir.join(name);
    let sidecar = if is_blueprint(&path) { place_file(&path) } else { dir.join(format!("{stem}.sdr")).join(format!("metadata.{ext}.lua")) };
    let (mut percent, mut title, mut author, mut last_opened) = (None, None, None, None);
    if let Ok(bytes) = fs::read(&sidecar) {
        let text = String::from_utf8_lossy(&bytes);
        percent = top_level(&text, "percent_finished").and_then(|v| v.parse::<f32>().ok()).filter(|p| (0.0..=1.0).contains(p));
        title = doc_prop(&text, "title").filter(|t| title_ok(t));
        author = doc_prop(&text, "authors").filter(|a| title_ok(a));
        last_opened = fs::metadata(&sidecar).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
    }
    let file_title = stem.replace('_', " ").trim().to_string();
    let title = title
        .or_else(|| Some(file_title).filter(|t| !t.is_empty() && title_ok(t)))
        .unwrap_or_else(|| fill("Untitled ({1})", &[&ext.to_ascii_lowercase()]));
    Book { path, title, author, ext: ext.into(), percent, last_opened }
}

/// Where the owner is in a blueprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The byte of the file the sheet starts with.
    pub at: usize,
    /// 0..=1
    pub percent: f32,
}

/// Beside KOReader's own files and written like them, so that `book` reads both.
fn place_file(blueprint: &Path) -> PathBuf {
    blueprint.with_extension("sdr").join("revive.lua")
}

pub fn read_place(blueprint: &Path) -> Option<Place> {
    let text = fs::read_to_string(place_file(blueprint)).ok()?;
    Some(Place { at: top_level(&text, "at")?.parse().ok()?, percent: top_level(&text, "percent_finished")?.parse().ok()? })
}

pub fn save_place(blueprint: &Path, p: &Place) -> io::Result<()> {
    let file = place_file(blueprint);
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write_atomic(&file, format!("return {{\n    [\"at\"] = {},\n    [\"percent_finished\"] = {},\n}}\n", p.at, p.percent).as_bytes())
}

/// The value of `    ["key"] = value,` at the top level of a sidecar (indented 4 spaces).
fn top_level<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("    [\"{key}\"] = ");
    text.lines().find_map(|l| l.strip_prefix(prefix.as_str())).map(|v| v.trim_end_matches(','))
}

/// `doc_props.<key>` (for `authors`, the first one), if not empty.
fn doc_prop(text: &str, key: &str) -> Option<String> {
    let prefix = format!("        [\"{key}\"] = \"");
    let value = text
        .lines()
        .skip_while(|l| *l != "    [\"doc_props\"] = {")
        .skip(1)
        .take_while(|l| !l.starts_with("    }"))
        .find_map(|l| l.strip_prefix(prefix.as_str()))
        .and_then(lua_string)?;
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

/// A Lua `%q` string after its opening quote, up to the closing quote or its first line
/// break (authors are one per line); `None` if it does not end on this line.
fn lua_string(rest: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\\' => match chars.next() {
                // `\` at the end of the line: an escaped line break.
                None => return Some(out),
                Some(e @ ('"' | '\\')) => out.push(e),
                // `\ddd` and `\r`: control characters, not shown.
                Some(d) if d.is_ascii_digit() => {
                    for _ in 0..2 {
                        chars.next_if(char::is_ascii_digit);
                    }
                }
                Some(_) => {}
            },
            c => out.push(c),
        }
    }
    None
}
