use revive_core::books::{read_folder, scan_books, sort_books, Book};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// A fresh documents folder per test, removed on drop.
struct Tree(PathBuf);
impl Tree {
    fn new(name: &str) -> Tree {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("revive-books-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Tree(p)
    }
    fn file(&self, rel: &str) -> PathBuf {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
        p
    }
    /// KOReader's sidecar for `book` (`Books/a.pdf` → `Books/a.sdr/metadata.pdf.lua`),
    /// last written `age_s` seconds ago.
    fn sidecar(&self, book: &str, body: &str, age_s: u64) {
        let (stem, ext) = book.rsplit_once('.').unwrap();
        let p = self.0.join(format!("{stem}.sdr/metadata.{ext}.lua"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, body).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(age_s)).unwrap();
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A sidecar as KOReader writes it (see frontend/dump.lua), with nested tables that also
/// hold `title` and `percent_finished`-like keys.
fn meta(percent: &str, props: &str) -> String {
    format!(
        "-- ./Books/x.sdr/metadata.pdf.lua\nreturn {{\n    [\"copt_font_base_weight\"] = 0,\n    [\"doc_props\"] = {{\n{props}    }},\n    [\"percent_finished\"] = {percent},\n    [\"stats\"] = {{\n        [\"title\"] = \"Stats title\",\n        [\"percent_finished\"] = 0.99,\n    }},\n}}\n"
    )
}

fn all(_: &str) -> bool {
    true
}

fn titles(books: &[Book]) -> Vec<&str> {
    books.iter().map(|b| b.title.as_str()).collect()
}

#[test]
fn scans_nested_folders_and_skips_junk() {
    let t = Tree::new("nested");
    t.file("Books/The_Stranger.pdf");
    let moby = t.file("Books/Deep/Nested/Moby Dick.EPUB");
    t.file("Comics/Tintin.cbz");
    for junk in ["You are Jailbroken.txt", ".hidden.epub", ".hidden/a.epub", "cover.jpg", "noext", "Books/Old.sdr/inner.epub"] {
        t.file(junk);
    }
    let books = scan_books(&t.0, all);
    assert_eq!(titles(&books), ["Moby Dick", "The Stranger", "Tintin"]);
    assert_eq!(books[0].path, moby);
    assert_eq!(books[0].ext, "EPUB");
    assert!(books.iter().all(|b| b.percent.is_none() && b.last_opened.is_none()));
    assert!(books.iter().all(|b| b.progress() == "new"));
}

#[test]
fn every_listed_extension_is_a_book() {
    let t = Tree::new("ext");
    for ext in ["epub", "pdf", "mobi", "azw", "azw3", "fb2", "djvu", "cbz"] {
        t.file(&format!("b.{ext}"));
    }
    assert_eq!(scan_books(&t.0, all).len(), 8);
}

#[test]
fn progress_title_and_author_come_from_the_sidecar() {
    let t = Tree::new("sidecar");
    t.file("Books/The_Stranger.pdf");
    t.sidecar("Books/The_Stranger.pdf", &meta("0.42", "        [\"authors\"] = \"Albert Camus\\\nSomeone Else\",\n        [\"title\"] = \"The \\\"Stranger\\\"\",\n"), 5);
    t.file("Books/Manifesto.pdf");
    t.sidecar("Books/Manifesto.pdf", &meta("1", ""), 10);
    t.file("Books/Almost.epub");
    t.sidecar("Books/Almost.epub", &meta("0.994", "        [\"title\"] = \"\",\n"), 20);
    t.file("Books/Fresh.epub");
    let books = scan_books(&t.0, all);
    assert_eq!(titles(&books), ["The \"Stranger\" · Albert Camus", "Manifesto", "Almost", "Fresh"]);
    assert_eq!(books[0].percent, Some(0.42));
    assert_eq!(books.iter().map(Book::progress).collect::<Vec<_>>(), ["42 %", "done", "99 %", "new"]);
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    let opened = books[0].last_opened.unwrap();
    assert!(opened <= now - 4 && opened >= now - 7, "mtime of the sidecar: {opened} vs {now}");
}

#[test]
fn opened_books_first_newest_first_then_the_rest_by_title() {
    let t = Tree::new("order");
    for (name, age) in [("old.pdf", 1000), ("new.pdf", 10), ("mid.pdf", 100)] {
        t.file(name);
        t.sidecar(name, &meta("0.5", ""), age);
    }
    for name in ["beta.epub", "Alpha.epub", "gamma.epub"] {
        t.file(name);
    }
    assert_eq!(titles(&scan_books(&t.0, all)), ["new", "mid", "old", "Alpha", "beta", "gamma"]);
}

#[test]
fn a_title_the_font_cannot_draw_falls_back_to_the_file_name() {
    let t = Tree::new("glyphs");
    t.file("Arabic/Al_Muqaddimah.epub");
    t.sidecar("Arabic/Al_Muqaddimah.epub", &meta("0.1", "        [\"title\"] = \"المقدمة\",\n"), 5);
    let books = scan_books(&t.0, |s: &str| s.is_ascii());
    assert_eq!(titles(&books), ["Al Muqaddimah"]);
    assert_eq!(books[0].percent, Some(0.1));
}

#[test]
fn garbage_or_unreadable_sidecars_never_panic() {
    let t = Tree::new("garbage");
    t.file("a.pdf");
    t.sidecar("a.pdf", "\u{0}\u{1}not lua at all [\"percent_finished\"] = banana", 5);
    t.file("b.epub");
    t.sidecar("b.epub", &meta("NaN", "        [\"title\"] = \"Unterminated\n"), 6);
    t.file("c.epub");
    fs::create_dir_all(t.0.join("c.sdr/metadata.epub.lua")).unwrap(); // a folder, not a file
    t.file("d.epub");
    t.sidecar("d.epub", &meta("7.5", ""), 7);
    let books = scan_books(&t.0, all);
    assert_eq!(books.len(), 4);
    assert!(books.iter().all(|b| b.percent.is_none_or(|p| (0.0..=1.0).contains(&p))));
    assert_eq!(books.iter().find(|b| b.title == "a").unwrap().percent, None);
}

#[test]
fn a_missing_folder_has_no_books() {
    assert!(scan_books(Path::new("/nonexistent/revive-documents"), all).is_empty());
}

#[test]
fn five_hundred_files_scan_quickly() {
    let t = Tree::new("many");
    for i in 0..500 {
        let name = format!("shelf{}/Book number {i}.epub", i % 10);
        t.file(&name);
        if i % 5 == 0 {
            t.sidecar(&name, &meta("0.3", "        [\"title\"] = \"A title\",\n"), i);
        }
    }
    let start = Instant::now();
    let books = scan_books(&t.0, all);
    let took = start.elapsed();
    assert_eq!(books.len(), 500);
    assert!(took < Duration::from_millis(200), "took {took:?}");
}

#[test]
fn a_folder_lists_its_folders_with_counts_then_its_own_books() {
    let t = Tree::new("folder");
    t.file("Want to Read/Dune.epub");
    t.file("Want to Read/Sci-Fi/Foundation.epub");
    t.file("Want to Read/Sci-Fi/Hyperion.epub");
    t.file("arabic/Al_Muqaddimah.epub");
    t.file("Read/.hidden.epub");
    t.file("Loose.pdf");
    t.file("Loose.sdr/metadata.pdf.lua");
    t.file("dictionaries/Oxford.mobi");
    t.file("Dictionaries2/x.epub");
    t.file(".git/a.epub");
    t.file("KUAL-KDK.azw2");
    let top = read_folder(&t.0, all);
    assert_eq!(top.folders, [("arabic".to_string(), 1), ("Dictionaries2".to_string(), 1), ("Read".to_string(), 0), ("Want to Read".to_string(), 2)]);
    assert_eq!(titles(&top.books), ["Loose"], "only this folder's own books");
    let inside = read_folder(&t.0.join("Want to Read"), all);
    assert_eq!(inside.folders, [("Sci-Fi".to_string(), 2)]);
    assert_eq!(titles(&inside.books), ["Dune"]);
    let empty = read_folder(&t.0.join("Read"), all);
    assert!(empty.folders.is_empty() && empty.books.is_empty());
    assert!(read_folder(&t.0.join("missing"), all).books.is_empty());
    assert_eq!(scan_books(&t.0, all).len(), 6, "dictionaries and azw2 are never books");
}

#[test]
fn folder_books_sort_by_recent_or_by_title() {
    let t = Tree::new("sort");
    for (name, age) in [("b old.pdf", 1000), ("c new.pdf", 10)] {
        t.file(name);
        t.sidecar(name, &meta("0.5", ""), age);
    }
    t.file("a fresh.epub");
    let mut books = read_folder(&t.0, all).books;
    assert_eq!(titles(&books), ["c new", "b old", "a fresh"]);
    sort_books(&mut books, true);
    assert_eq!(titles(&books), ["a fresh", "b old", "c new"]);
    sort_books(&mut books, false);
    assert_eq!(titles(&books), ["c new", "b old", "a fresh"]);
}

#[test]
fn a_name_the_font_cannot_draw_and_no_title_is_untitled() {
    let t = Tree::new("untitled");
    t.file("كتاب.epub");
    t.file("Latin.EPUB");
    let books = read_folder(&t.0, |s: &str| s.is_ascii()).books;
    assert_eq!(titles(&books), ["Latin", "Untitled (epub)"]);
}
