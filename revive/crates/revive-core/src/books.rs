//! The books in the documents folder, with KOReader's reading progress from its sidecar
//! files (`<book without extension>.sdr/metadata.<ext>.lua`, written by its dump.lua).
use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// File types listed, lower case. Not `txt`: the Kindle's own notes ("You are
/// Jailbroken.txt") would show up as books.
pub const BOOK_EXTENSIONS: [&str; 8] = ["epub", "pdf", "mobi", "azw", "azw3", "fb2", "djvu", "cbz"];

/// From this far on a book counts as finished.
pub const DONE_AT: f32 = 0.995;

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub path: PathBuf,
    /// KOReader's title for it (with the first author), or the file name.
    pub title: String,
    /// The extension as written.
    pub ext: String,
    /// 0..=1, the sidecar's `percent_finished`.
    pub percent: Option<f32>,
    /// When KOReader last saved the sidecar (Unix seconds): the last time it was read.
    pub last_opened: Option<u64>,
}

impl Book {
    /// `42 %`, `done`, or `new` (never opened, or no progress saved).
    pub fn progress(&self) -> String {
        match self.percent {
            Some(p) if p >= DONE_AT => "done".into(),
            Some(p) => format!("{} %", (p * 100.0).round() as u32),
            None => "new".into(),
        }
    }
}

/// Every book under `root`, folders inside it too (hidden entries, `.sdr` folders and names
/// that are not UTF-8 are skipped): opened books first, most recently read first, then the
/// rest by title. `title_ok` says whether KOReader's title can be shown; if not, the file
/// name is. Unreadable folders and sidecars are skipped.
pub fn scan_books(root: &Path, title_ok: impl Fn(&str) -> bool) -> Vec<Book> {
    let mut books = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let (name, Ok(kind)) = (entry.file_name(), entry.file_type()) else { continue };
            let Some(name) = name.to_str().filter(|n| !n.starts_with('.')) else { continue };
            if kind.is_dir() && !name.ends_with(".sdr") {
                dirs.push(entry.path());
            } else if kind.is_file() {
                books.extend(book(&dir, name, &title_ok));
            }
        }
    }
    books.sort_by_cached_key(|b| (b.last_opened.is_none(), Reverse(b.last_opened), b.title.to_lowercase(), b.path.clone()));
    books
}

fn book(dir: &Path, name: &str, title_ok: &impl Fn(&str) -> bool) -> Option<Book> {
    let (stem, ext) = name.rsplit_once('.')?;
    if !BOOK_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
        return None;
    }
    let sidecar = dir.join(format!("{stem}.sdr")).join(format!("metadata.{ext}.lua"));
    let (mut percent, mut title, mut last_opened) = (None, None, None);
    if let Ok(bytes) = fs::read(&sidecar) {
        let text = String::from_utf8_lossy(&bytes);
        percent = top_level(&text, "percent_finished").and_then(|v| v.parse::<f32>().ok()).filter(|p| (0.0..=1.0).contains(p));
        title = doc_title(&text).filter(|t| title_ok(t));
        last_opened = fs::metadata(&sidecar).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs());
    }
    let title = title.unwrap_or_else(|| stem.replace('_', " ").trim().to_string());
    Some(Book { path: dir.join(name), title, ext: ext.into(), percent, last_opened })
}

/// The value of `    ["key"] = value,` at the top level of a sidecar (indented 4 spaces).
fn top_level<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("    [\"{key}\"] = ");
    text.lines().find_map(|l| l.strip_prefix(prefix.as_str())).map(|v| v.trim_end_matches(','))
}

/// `doc_props.title`, then ` · ` and the first of `doc_props.authors` if there is one.
fn doc_title(text: &str) -> Option<String> {
    let props: Vec<&str> = text
        .lines()
        .skip_while(|l| *l != "    [\"doc_props\"] = {")
        .skip(1)
        .take_while(|l| !l.starts_with("    }"))
        .collect();
    let field = |key: &str| {
        let prefix = format!("        [\"{key}\"] = \"");
        let value = props.iter().find_map(|l| l.strip_prefix(prefix.as_str())).and_then(lua_string)?;
        Some(value.trim().to_string()).filter(|v| !v.is_empty())
    };
    let title = field("title")?;
    Some(match field("authors") {
        Some(author) => format!("{title} · {author}"),
        None => title,
    })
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
