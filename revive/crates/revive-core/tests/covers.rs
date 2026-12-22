use revive_core::covers::{build_cover, build_pdf_cover, cached_cover, cover_file, cover_from_image, epub_cover_image, store_cover, Cached, COVER_H, COVER_W};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

mod support;
use support::{container, epub, fake_koreader, opf, png, zip, JPEG};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("revive-covers-{}-{name}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_opf_cover_meta_names_the_image() {
    let d = Dir::new("meta");
    let other = png(4, 4, 255);
    let book = zip(&[
        ("mimetype", b"application/epub+zip", false),
        ("META-INF/container.xml", container("OEBPS/content.opf").as_bytes(), true),
        (
            "OEBPS/content.opf",
            opf(
                r#"<meta content="img1" name="cover"/>"#,
                r#"<item id="img0" href="images/other.png" media-type="image/png"/><item href="images/My%20Cover.jpg" id="img1" media-type="image/jpeg"/>"#,
            )
            .as_bytes(),
            true,
        ),
        ("OEBPS/images/other.png", &other, false),
        ("OEBPS/images/My Cover.jpg", JPEG, false),
    ]);
    let p = d.write("book.epub", &book);
    assert_eq!(epub_cover_image(&p).unwrap(), JPEG);
}

#[test]
fn epub3_cover_image_property_and_parent_paths() {
    let d = Dir::new("epub3");
    let cover = png(8, 8, 0);
    let book = zip(&[
        ("META-INF/container.xml", container("EPUB/package.opf").as_bytes(), false),
        (
            "EPUB/package.opf",
            opf("", r#"<item id="a" href="../Images/fig.png" media-type="image/png"/><item id="b" properties="svg cover-image" href="../Images/front.png" media-type="image/png"/>"#).as_bytes(),
            false,
        ),
        ("Images/fig.png", &png(8, 8, 255), true),
        ("Images/front.png", &cover, true),
    ]);
    let p = d.write("book.epub", &book);
    assert_eq!(epub_cover_image(&p).unwrap(), cover);
}

#[test]
fn an_image_called_cover_is_the_last_resort() {
    let d = Dir::new("named");
    let cover = png(8, 8, 0);
    let items = r#"<item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="fig" href="fig1.png" media-type="image/png"/><item id="i2" href="TitleCover.png" media-type="image/png"/>"#;
    let book = zip(&[
        ("META-INF/container.xml", container("content.opf").as_bytes(), false),
        ("content.opf", opf("", items).as_bytes(), false),
        ("fig1.png", &png(8, 8, 255), false),
        ("TitleCover.png", &cover, false),
    ]);
    assert_eq!(epub_cover_image(&d.write("b.epub", &book)).unwrap(), cover);
}

#[test]
fn no_cover_or_broken_files_are_errors_never_panics() {
    let d = Dir::new("broken");
    let figure_only = zip(&[
        ("META-INF/container.xml", container("content.opf").as_bytes(), false),
        ("content.opf", opf("", r#"<item id="fig" href="fig1.png" media-type="image/png"/>"#).as_bytes(), false),
        ("fig1.png", &png(8, 8, 255), false),
    ]);
    let good = zip(&[
        ("META-INF/container.xml", container("content.opf").as_bytes(), false),
        ("content.opf", opf(r#"<meta name="cover" content="c"/>"#, r#"<item id="c" href="c.jpg" media-type="image/jpeg"/>"#).as_bytes(), false),
        ("c.jpg", JPEG, true),
    ]);
    let mut garbage_deflate = good.clone();
    // The second "c.jpg": the entry's own header (the first is in the OPF), then its data.
    let at = garbage_deflate.windows(5).enumerate().filter(|(_, w)| *w == b"c.jpg").nth(1).unwrap().0 + 5;
    for b in &mut garbage_deflate[at..at + 40] {
        *b = 0xff;
    }
    let mut huge = good.clone();
    let cd = huge.windows(4).rposition(|w| w == [0x50, 0x4b, 0x01, 0x02]).unwrap();
    huge[cd + 20..cd + 28].copy_from_slice(&[0xff; 8]); // 4 GB sizes for the last entry
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("figure only", figure_only),
        ("not a zip", b"PK\x03\x04 nothing more".to_vec()),
        ("empty", Vec::new()),
        ("truncated", good[..good.len() / 2].to_vec()),
        ("no container", zip(&[("content.opf", b"<package/>", false)])),
        ("garbage deflate", garbage_deflate),
        ("huge entry", huge),
    ];
    for (what, bytes) in cases {
        let p = d.write("x.epub", &bytes);
        assert!(epub_cover_image(&p).and_then(|b| cover_from_image(&b).map(|_| ())).is_err(), "{what}");
    }
    assert!(epub_cover_image(Path::new("/nonexistent/book.epub")).is_err());
    assert!(cover_from_image(b"GIF89a....").is_err());
    assert!(cover_from_image(&JPEG[..200]).is_err());
}

#[test]
fn covers_are_fitted_on_white_and_dithered_to_sixteen_greys() {
    let wide = cover_from_image(&png(300, 100, 0)).unwrap();
    assert_eq!((wide.width, wide.height), (COVER_W, COVER_H));
    assert!(wide.pixels.iter().all(|&p| p % 17 == 0), "16 panel levels only");
    let mid = COVER_W / 2;
    assert_eq!(wide.get(mid, 2), 255, "white above");
    assert_eq!(wide.get(mid, COVER_H / 2), 0, "the black image in the middle");
    assert_eq!(wide.get(mid, COVER_H - 3), 255, "white below");
    let grey = cover_from_image(&png(132, 176, 120)).unwrap();
    let mean = grey.pixels.iter().map(|&p| p as u32).sum::<u32>() / grey.pixels.len() as u32;
    assert!((112..=128).contains(&mean), "dithering keeps the mean grey: {mean}");
    assert!(grey.pixels.contains(&119) && grey.pixels.contains(&136), "mixes the nearest levels");
}

#[test]
fn jpeg_covers_decode() {
    let c = cover_from_image(JPEG).unwrap();
    assert_eq!((c.width, c.height), (COVER_W, COVER_H));
    assert!(c.pixels.contains(&0), "the black box");
    assert!(c.pixels.iter().any(|&p| p >= 238), "the light top");
}

#[test]
fn the_cache_holds_covers_and_no_cover_markers_per_book_version() {
    let d = Dir::new("cache");
    let cache = d.0.join("cache");
    let good = zip(&[
        ("META-INF/container.xml", container("content.opf").as_bytes(), false),
        ("content.opf", opf(r#"<meta name="cover" content="c"/>"#, r#"<item id="c" href="c.jpg" media-type="image/jpeg"/>"#).as_bytes(), true),
        ("c.jpg", JPEG, false),
    ]);
    let book = d.write("good.epub", &good);
    let broken = d.write("broken.epub", b"not a zip");
    assert!(matches!(cached_cover(&cache, &book), Cached::Missing));
    assert!(build_cover(&cache, &book));
    match cached_cover(&cache, &book) {
        Cached::Cover(f) => assert_eq!((f.width, f.height), (COVER_W, COVER_H)),
        _ => panic!("the cover is cached"),
    }
    assert!(!build_cover(&cache, &broken));
    assert!(matches!(cached_cover(&cache, &broken), Cached::NoCover), "not tried again");
    // A changed book is a new version: built again.
    fs::File::options().write(true).open(&book).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
    assert!(matches!(cached_cover(&cache, &book), Cached::Missing));
    assert!(matches!(cached_cover(&cache, Path::new("/nonexistent/a.epub")), Cached::NoCover));
    // The cover of the EPUB helper is found too, and a stored cover is read back.
    let other = d.write("other.epub", &epub(&png(30, 40, 0)));
    assert!(build_cover(&cache, &other));
    let art = k4_platform::GrayFrame::new(COVER_W, COVER_H, 17);
    assert!(store_cover(&cache, &broken, &art));
    assert!(matches!(cached_cover(&cache, &broken), Cached::Cover(f) if f == art));
    // A damaged cache file counts as missing: built again.
    assert!(build_cover(&cache, &book));
    for f in fs::read_dir(&cache).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")) {
        fs::write(&f, png(10, 10, 0)).unwrap();
    }
    assert!(matches!(cached_cover(&cache, &book), Cached::Missing));
}

#[test]
fn images_too_big_for_the_kindle_are_refused_before_decoding() {
    let big_png = cover_from_image(&png(3000, 3000, 0)).err().unwrap();
    assert!(big_png.contains("too large"), "{big_png}");
    // Only the header of a 2600×2600 progressive RGB JPEG: refused before its scans are read.
    let progressive = cover_from_image(include_bytes!("fixtures/progressive-header.jpg")).err().unwrap();
    assert!(progressive.contains("too large"), "{progressive}");
    // A baseline JPEG is decoded at 1/8 size, row by row: even a big one is fine (the
    // owner's Arabic books have 4800×6400 covers).
    let baseline = cover_from_image(include_bytes!("fixtures/big-baseline.jpg")).unwrap();
    assert_eq!((baseline.width, baseline.height), (COVER_W, COVER_H));
    let d = Dir::new("big");
    let book = d.write("big.epub", &epub(&png(3000, 3000, 0)));
    assert!(!build_cover(&d.0.join("cache"), &book));
    assert!(matches!(cached_cover(&d.0.join("cache"), &book), Cached::NoCover), "a made-up cover");
}

#[test]
fn lossless_jpegs_are_refused_without_decoding() {
    // Only the header of a 4000×4000 lossless (SOF3) JPEG: lossless decoding ignores the
    // 1/8 scale and allocates full-size buffers from the header, so it is never tried.
    let header = include_bytes!("fixtures/lossless-header.jpg");
    let e = cover_from_image(header).err().unwrap();
    assert!(e.contains("lossless"), "{e}");
    let d = Dir::new("lossless");
    let book = d.write("l.epub", &epub(header));
    assert!(!build_cover(&d.0.join("cache"), &book));
    assert!(matches!(cached_cover(&d.0.join("cache"), &book), Cached::NoCover), "a made-up cover");
}

#[test]
fn a_build_that_never_finished_is_tried_once_more_then_given_up() {
    let d = Dir::new("try");
    let cache = d.0.join("cache");
    let book = d.write("book.epub", &epub(JPEG));
    let try_file = cover_file(&cache, &book).unwrap().with_extension("try");
    fs::create_dir_all(&cache).unwrap();
    // One build was cut short (home quit, or the Kindle killed it): one more try.
    fs::write(&try_file, "1").unwrap();
    assert!(build_cover(&cache, &book));
    assert!(!try_file.exists(), "a finished build leaves no marker");
    assert!(matches!(cached_cover(&cache, &book), Cached::Cover(_)));
    // Two were cut short: given up without decoding.
    let other = d.write("other.epub", &epub(JPEG));
    let try_other = cover_file(&cache, &other).unwrap().with_extension("try");
    fs::write(&try_other, "2").unwrap();
    assert!(!build_cover(&cache, &other));
    assert!(matches!(cached_cover(&cache, &other), Cached::NoCover));
    assert!(!try_other.exists());
}

#[test]
fn koreader_draws_the_first_page_of_a_pdf() {
    let d = Dir::new("pdf");
    let cache = d.0.join("cache");
    let koreader = fake_koreader(&d.0);
    let good = d.write("good.pdf", b"%PDF");
    assert!(build_pdf_cover(&cache, &good, &koreader));
    // The page is 1 wide and 2 high, black over white: centred, as high as the cover.
    let Cached::Cover(f) = cached_cover(&cache, &good) else { panic!("the cover is cached") };
    assert_eq!((f.get(COVER_W / 2, 10), f.get(COVER_W / 2, COVER_H - 10), f.get(2, 10)), (0, 255, 255));
    // A failure, half a page and no page at all: a made-up cover.
    for name in ["broken.pdf", "short.pdf", "silent.pdf"] {
        let book = d.write(name, b"x");
        assert!(!build_pdf_cover(&cache, &book, &koreader));
        assert!(matches!(cached_cover(&cache, &book), Cached::NoCover), "{name}");
    }
}

#[test]
fn an_unwritable_cache_builds_nothing() {
    let d = Dir::new("ro");
    let cache = d.write("cache", b"a file, not a folder");
    let book = d.write("book.epub", &epub(JPEG));
    assert!(!build_cover(&cache, &book));
    assert!(matches!(cached_cover(&cache, &book), Cached::Missing));
}
