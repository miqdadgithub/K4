//! Book covers for the Books tab's cover view. An EPUB's cover image (the one its OPF
//! names) or a PDF's first page (drawn by KOReader) is made grey, fitted into `COVER_W`×`COVER_H` on white, dithered to the panel's
//! 16 greys and cached as a PNG named after the book's path, size and time. A book with no
//! usable cover gets an empty `.none` marker instead, so it is not tried again.
use k4_platform::GrayFrame;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::fsutil::write_atomic;

/// A cover's size: three columns and three rows of them, with a title line each, fill the
/// Books tab under its header.
pub const COVER_W: u32 = 132;
pub const COVER_H: u32 = 176;

// The Kindle 4 has 256 MB for everything; a cover must never take more than a few tens.
/// Archive entries bigger than this, packed or not, are not read.
const MAX_ENTRY: u64 = 8 << 20;
/// PNGs with more pixels than this are not decoded (they are decoded whole).
const MAX_PIXELS: u64 = 8_000_000;
/// A baseline JPEG is decoded at 1/8 size row by row (a 4800×6400 one peaks at ~6 MB);
/// the cap bounds the CPU time on the Kindle.
const MAX_BASELINE_PIXELS: u64 = 32_000_000;
/// A PNG is decoded whole into a buffer of at most this many bytes.
const MAX_PNG_BUFFER: usize = 32 << 20;
/// A progressive JPEG keeps every coefficient (2 bytes, each component) until it is done.
const MAX_JPEG_COEFFICIENTS: u64 = 32 << 20;

/// What drawing a PDF's first page may take: the owner's need 1.6 s at most.
const PDF_CPU_S: libc::rlim_t = 30;
const PDF_MEMORY: libc::rlim_t = 128 << 20;

pub enum Cached {
    Cover(GrayFrame),
    /// The book has no usable cover (or cannot be read): draw a made-up one.
    NoCover,
    /// Not built yet (or the cache file is damaged).
    Missing,
}

/// What the cache holds for `book` as it is now.
pub fn cached_cover(dir: &Path, book: &Path) -> Cached {
    let Some(file) = cover_file(dir, book) else { return Cached::NoCover };
    if let Some(cover) = load_png(&file) {
        Cached::Cover(cover)
    } else if file.with_extension("none").exists() {
        Cached::NoCover
    } else {
        Cached::Missing
    }
}

/// Builds an EPUB's cover into the cache, or its `.none` marker when it has no usable
/// cover; true if a cover was made. Problems are printed to stderr.
pub fn build_cover(dir: &Path, book: &Path) -> bool {
    build(dir, book, || epub_cover_image(book).and_then(|image| cover_from_image(&image)))
}

/// As `build_cover`, for a PDF: its first page, drawn by the KOReader in folder `koreader`.
pub fn build_pdf_cover(dir: &Path, book: &Path, koreader: &Path) -> bool {
    build(dir, book, || pdf_first_page(book, koreader))
}

fn build(dir: &Path, book: &Path, make: impl FnOnce() -> Result<GrayFrame, String>) -> bool {
    let Some(file) = cover_file(dir, book) else { return false };
    // Each start is counted in `.try`, which a finished build removes: a build cut short
    // (home quit, or the Kindle killed it) is tried once more, then given up for good.
    let try_file = file.with_extension("try");
    let started: u32 = fs::read_to_string(&try_file).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    if started >= 2 {
        eprintln!("revive: covers: {}: given up after {started} unfinished tries", book.display());
        store(dir, book, "none", &[]);
        let _ = fs::remove_file(&try_file);
        return false;
    }
    if let Err(e) = fs::create_dir_all(dir).and_then(|_| write_atomic(&try_file, (started + 1).to_string().as_bytes())) {
        eprintln!("revive: covers: cannot write {}: {e}", try_file.display());
        return false;
    }
    let made = match make() {
        Ok(cover) => store_cover(dir, book, &cover),
        Err(e) => {
            eprintln!("revive: covers: {}: {e}", book.display());
            store(dir, book, "none", &[]);
            false
        }
    };
    let _ = fs::remove_file(&try_file);
    made
}

/// Puts `cover` in the cache as `book`'s current cover; false (printed) if it cannot.
pub fn store_cover(dir: &Path, book: &Path, cover: &GrayFrame) -> bool {
    store(dir, book, "png", &encode_png(cover))
}

fn store(dir: &Path, book: &Path, ext: &str, bytes: &[u8]) -> bool {
    let Some(file) = cover_file(dir, book).map(|f| f.with_extension(ext)) else { return false };
    match fs::create_dir_all(dir).and_then(|_| write_atomic(&file, bytes)) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("revive: covers: cannot write {}: {e}", file.display());
            false
        }
    }
}

/// Where `book`'s cover is cached: `<dir>/<FNV-1a of the path, size, time and cover
/// size>.png`, with its `.none` and `.try` markers beside it.
pub fn cover_file(dir: &Path, book: &Path) -> Option<PathBuf> {
    let meta = fs::metadata(book).ok()?;
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let bytes = book.as_os_str().as_bytes().iter().copied().chain(meta.len().to_le_bytes()).chain(mtime.to_le_bytes()).chain(COVER_W.to_le_bytes()).chain(COVER_H.to_le_bytes());
    for b in bytes {
        hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    Some(dir.join(format!("{hash:016x}.png")))
}

// ---------------------------------------------------------------- EPUB

/// The cover image's bytes: the item the OPF's `<meta name="cover">` names, else the item
/// with `properties="cover-image"`, else the first image whose id or file name says
/// "cover".
pub fn epub_cover_image(book: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(book).map_err(|e| e.to_string())?;
    let entries = zip_entries(&mut f)?;
    let mut read = |name: &str| {
        let entry = entries.iter().find(|e| e.name == name).or_else(|| entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)));
        read_entry(&mut f, entry.ok_or_else(|| format!("no {name}"))?)
    };
    let container = String::from_utf8_lossy(&read("META-INF/container.xml")?).into_owned();
    let opf_path = tags(&container, "rootfile").find_map(|t| attr(t, "full-path")).ok_or("no rootfile")?;
    let opf = String::from_utf8_lossy(&read(&opf_path)?).into_owned();
    let href = cover_href(&opf).ok_or("no cover image")?;
    let dir = opf_path.rsplit_once('/').map_or("", |(d, _)| d);
    read(&resolve(dir, &href))
}

fn cover_href(opf: &str) -> Option<String> {
    let items: Vec<&str> = tags(opf, "item").collect();
    let image = |t: &&&str| attr(t, "media-type").is_some_and(|m| m.starts_with("image/"));
    let href = |t: &&str| attr(t, "href");
    // Some writers put the file name in `content` instead of the id.
    let meta = tags(opf, "meta").find(|t| attr(t, "name").as_deref() == Some("cover")).and_then(|t| attr(t, "content"));
    let named = meta.and_then(|c| items.iter().filter(image).find(|t| attr(t, "id").as_deref() == Some(&c) || href(t).as_deref() == Some(&c)));
    let property = || items.iter().find(|t| attr(t, "properties").is_some_and(|p| p.split_whitespace().any(|w| w == "cover-image")));
    let called = || items.iter().filter(image).find(|t| [attr(t, "id"), href(t)].into_iter().flatten().any(|v| v.to_lowercase().contains("cover")));
    named.or_else(property).or_else(called).and_then(href)
}

/// The tags called `name` (any namespace prefix), as their text after `<`.
fn tags<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    xml.split('<').skip(1).filter_map(move |s| {
        let tag = s.split('>').next()?;
        let tag_name = tag.split(|c: char| c.is_whitespace() || c == '/').next()?;
        (tag_name.rsplit(':').next()? == name).then_some(tag)
    })
}

/// The value of attribute `name` in a tag's text.
fn attr(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name).map(|i| i + from) {
        from = i + name.len();
        if !tag[..i].ends_with(|c: char| c.is_whitespace()) {
            continue;
        }
        let Some(value) = tag[from..].trim_start().strip_prefix('=') else { continue };
        let value = value.trim_start();
        let quote = value.chars().next().filter(|&q| q == '"' || q == '\'')?;
        let end = value[1..].find(quote)?;
        let raw = &value[1..1 + end];
        return Some(raw.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"));
    }
    None
}

/// `href` (percent-encoded, perhaps with `..`) from the folder `dir` inside the archive.
fn resolve(dir: &str, href: &str) -> String {
    let raw = href.split('#').next().unwrap_or("").as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let hex = raw.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(b)) => {
                bytes.push(b);
                i += 3;
            }
            (b, _) => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    let href = String::from_utf8_lossy(&bytes);
    let mut parts: Vec<&str> = if href.starts_with('/') { Vec::new() } else { dir.split('/').filter(|s| !s.is_empty()).collect() };
    for seg in href.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

// ---------------------------------------------------------------- zip

struct Entry {
    name: String,
    method: u16,
    packed: u64,
    size: u64,
    offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u64 {
    u16::from_le_bytes([b[i], b[i + 1]]) as u64
}

fn u32_at(b: &[u8], i: usize) -> u64 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64
}

/// The entries of a zip archive, from its central directory (no ZIP64).
fn zip_entries(f: &mut File) -> Result<Vec<Entry>, String> {
    let io = |e: std::io::Error| e.to_string();
    let len = f.seek(SeekFrom::End(0)).map_err(io)?;
    let tail_len = len.min(22 + 65_535);
    let mut tail = vec![0; tail_len as usize];
    f.seek(SeekFrom::Start(len - tail_len)).map_err(io)?;
    f.read_exact(&mut tail).map_err(io)?;
    let end = tail.windows(4).rposition(|w| w == [0x50, 0x4b, 0x05, 0x06]).filter(|&i| i + 22 <= tail.len()).ok_or("not a zip archive")?;
    let e = &tail[end..];
    let (count, cd_size, cd_offset) = (u16_at(e, 10), u32_at(e, 12), u32_at(e, 16));
    if cd_size > MAX_ENTRY || cd_offset + cd_size > len {
        return Err("bad zip directory".into());
    }
    let mut cd = vec![0; cd_size as usize];
    f.seek(SeekFrom::Start(cd_offset)).map_err(io)?;
    f.read_exact(&mut cd).map_err(io)?;
    let mut entries = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        let h = cd.get(at..at + 46).filter(|h| u32_at(h, 0) == 0x0201_4b50).ok_or("bad zip directory entry")?;
        let (n, extra, comment) = (u16_at(h, 28) as usize, u16_at(h, 30) as usize, u16_at(h, 32) as usize);
        let name = cd.get(at + 46..at + 46 + n).ok_or("bad zip directory entry")?;
        entries.push(Entry {
            name: String::from_utf8_lossy(name).into_owned(),
            method: u16_at(h, 10) as u16,
            packed: u32_at(h, 20),
            size: u32_at(h, 24),
            offset: u32_at(h, 42),
        });
        at += 46 + n + extra + comment;
    }
    Ok(entries)
}

fn read_entry(f: &mut File, e: &Entry) -> Result<Vec<u8>, String> {
    if e.packed > MAX_ENTRY || e.size > MAX_ENTRY {
        return Err(format!("{} is too big", e.name));
    }
    let io = |e: std::io::Error| e.to_string();
    let mut h = [0u8; 30];
    f.seek(SeekFrom::Start(e.offset)).map_err(io)?;
    f.read_exact(&mut h).map_err(io)?;
    if u32_at(&h, 0) != 0x0403_4b50 {
        return Err(format!("{}: bad zip entry", e.name));
    }
    f.seek(SeekFrom::Current((u16_at(&h, 26) + u16_at(&h, 28)) as i64)).map_err(io)?;
    let mut packed = vec![0; e.packed as usize];
    f.read_exact(&mut packed).map_err(io)?;
    match e.method {
        0 => Ok(packed),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, e.size as usize).map_err(|_| format!("{}: bad compressed data", e.name)),
        m => Err(format!("{}: compression method {m}", e.name)),
    }
}

// ---------------------------------------------------------------- PDF

/// Page 1 of a PDF as a cover. KOReader's own PDF library draws it at twice the cover's
/// size, which `fit` then smooths; a page that needs too much time or memory is given up.
fn pdf_first_page(book: &Path, koreader: &Path) -> Result<GrayFrame, String> {
    let mut cmd = Command::new(koreader.join("luajit"));
    cmd.args(["-e", include_str!("pdf_cover.lua")])
        .current_dir(koreader)
        .env("REVIVE_BOOK", book)
        .env("REVIVE_W", (2 * COVER_W).to_string())
        .env("REVIVE_H", (2 * COVER_H).to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::inherit());
    // SAFETY: setrlimit is async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            for (what, max) in [(libc::RLIMIT_CPU, PDF_CPU_S), (libc::RLIMIT_AS, PDF_MEMORY)] {
                if libc::setrlimit(what, &libc::rlimit { rlim_cur: max, rlim_max: max }) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let out = cmd.output().map_err(|e| format!("cannot run KOReader's luajit: {e}"))?;
    if !out.status.success() {
        return Err(format!("KOReader cannot draw page 1: {}", out.status));
    }
    let (w, h, grey) = read_pgm(&out.stdout).ok_or("KOReader drew no page")?;
    Ok(dither(fit(w, h, grey, (COVER_W, COVER_H))))
}

/// The PGM in `out`, after any warnings the PDF library printed.
fn read_pgm(out: &[u8]) -> Option<(u32, u32, &[u8])> {
    let start = out.windows(3).position(|w| w == b"P5\n")? + 3;
    let mut parts = out[start..].splitn(3, |&b| b == b'\n');
    let (w, h) = std::str::from_utf8(parts.next()?).ok()?.split_once(' ')?;
    let (w, h): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
    let grey = parts.nth(1)?;
    (w > 0 && h > 0 && grey.len() as u64 == w as u64 * h as u64).then_some((w, h, grey))
}

// ---------------------------------------------------------------- images

/// A JPEG or PNG made into a cover: grey, fitted into `COVER_W`×`COVER_H` on white and
/// dithered to 16 greys.
pub fn cover_from_image(bytes: &[u8]) -> Result<GrayFrame, String> {
    picture(bytes, (COVER_W, COVER_H))
}

/// Width and height of the PNG or JPEG in `file`, read from its first bytes.
pub fn picture_size(file: &Path) -> Option<(u32, u32)> {
    let mut f = BufReader::new(File::open(file).ok()?);
    if f.fill_buf().ok()?.starts_with(b"\x89PNG") {
        return Some(png::Decoder::new(f).read_info().ok()?.info().size());
    }
    let mut d = jpeg_decoder::Decoder::new(f);
    d.read_info().ok()?;
    d.info().map(|i| (i.width as u32, i.height as u32)).filter(|&(w, h)| w > 0 && h > 0)
}

/// `cover_from_image` for a place of `size`.
pub fn picture(bytes: &[u8], size: (u32, u32)) -> Result<GrayFrame, String> {
    let (w, h, grey) = if bytes.starts_with(&[0xff, 0xd8]) {
        decode_jpeg(bytes, size)?
    } else if bytes.starts_with(b"\x89PNG") {
        decode_png(bytes, MAX_PIXELS)?
    } else {
        return Err("not a JPEG or PNG image".into());
    };
    if w == 0 || h == 0 || grey.len() != w as usize * h as usize {
        return Err("bad image size".into());
    }
    Ok(dither(fit(w, h, &grey, size)))
}

fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((r as u32 * 77 + g as u32 * 150 + b as u32 * 29) >> 8) as u8
}

/// `grey` with `alpha` over white.
fn over_white(grey: u8, alpha: u8) -> u8 {
    (255 - ((255 - grey as u32) * alpha as u32) / 255) as u8
}

fn decode_jpeg(bytes: &[u8], size: (u32, u32)) -> Result<(u32, u32, Vec<u8>), String> {
    use jpeg_decoder::{CodingProcess, PixelFormat};
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    d.read_info().map_err(|e| e.to_string())?;
    let info = d.info().ok_or("no JPEG header")?;
    let pixels = info.width as u64 * info.height as u64;
    let components = match info.pixel_format {
        PixelFormat::L8 | PixelFormat::L16 => 1,
        PixelFormat::RGB24 => 3,
        PixelFormat::CMYK32 => 4,
    };
    // Lossless ignores `scale` and allocates full-size buffers from the header alone.
    if info.coding_process == CodingProcess::Lossless {
        return Err("lossless JPEG".into());
    }
    let progressive = info.coding_process == CodingProcess::DctProgressive;
    let fits = if progressive { pixels * 2 * components <= MAX_JPEG_COEFFICIENTS } else { pixels <= MAX_BASELINE_PIXELS };
    if !fits {
        return Err("image too large".into());
    }
    // Decoding at 1/2, 1/4 or 1/8 size (still at least `size`) is much faster.
    d.scale(size.0 as u16, size.1 as u16).map_err(|e| e.to_string())?;
    let px = d.decode().map_err(|e| e.to_string())?;
    let info = d.info().ok_or("no JPEG header")?;
    let grey = match info.pixel_format {
        PixelFormat::L8 => px,
        PixelFormat::L16 => px.as_chunks::<2>().0.iter().map(|&[a, b]| (u16::from_ne_bytes([a, b]) >> 8) as u8).collect(),
        PixelFormat::RGB24 => px.as_chunks::<3>().0.iter().map(|&[r, g, b]| luma(r, g, b)).collect(),
        PixelFormat::CMYK32 => {
            let ink = |c: u8, k: u8| ((255 - c as u32) * (255 - k as u32) / 255) as u8;
            px.as_chunks::<4>().0.iter().map(|&[c, m, y, k]| luma(ink(c, k), ink(m, k), ink(y, k))).collect()
        }
    };
    Ok((info.width as u32, info.height as u32, grey))
}

/// A PNG as (width, height, 8-bit grey over white); refused before decoding if it has more
/// than `max_pixels` pixels.
pub fn decode_png(bytes: &[u8], max_pixels: u64) -> Result<(u32, u32, Vec<u8>), String> {
    use png::ColorType;
    let mut d = png::Decoder::new(Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info().map_err(|e| e.to_string())?;
    let (w, h) = r.info().size();
    if w as u64 * h as u64 > max_pixels.min(MAX_PIXELS) {
        return Err("image too large".into());
    }
    let mut buf = vec![0; r.output_buffer_size().filter(|&n| n <= MAX_PNG_BUFFER).ok_or("image too large")?];
    let out = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (color, _) = r.output_color_type();
    let pixels = &buf[..out.buffer_size()];
    let grey = match color {
        ColorType::Grayscale | ColorType::Indexed => pixels.to_vec(),
        ColorType::GrayscaleAlpha => pixels.as_chunks::<2>().0.iter().map(|&[g, a]| over_white(g, a)).collect(),
        ColorType::Rgb => pixels.as_chunks::<3>().0.iter().map(|&[r, g, b]| luma(r, g, b)).collect(),
        ColorType::Rgba => pixels.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| over_white(luma(r, g, b), a)).collect(),
    };
    Ok((w, h, grey))
}

/// Scales `grey` (`w`×`h`) to fit `size`, averaging the pixels each one covers, centred
/// on white.
fn fit(w: u32, h: u32, grey: &[u8], (to_w, to_h): (u32, u32)) -> GrayFrame {
    let scale = (to_w as f64 / w as f64).min(to_h as f64 / h as f64);
    let fw = ((w as f64 * scale).round() as u64).clamp(1, to_w as u64);
    let fh = ((h as f64 * scale).round() as u64).clamp(1, to_h as u64);
    let (w, h) = (w as u64, h as u64);
    let (ox, oy) = ((to_w as u64 - fw) / 2, (to_h as u64 - fh) / 2);
    let mut out = GrayFrame::new(to_w, to_h, 255);
    for y in 0..fh {
        let y0 = y * h / fh;
        let y1 = ((y + 1) * h / fh).max(y0 + 1);
        for x in 0..fw {
            let x0 = x * w / fw;
            let x1 = ((x + 1) * w / fw).max(x0 + 1);
            let sum: u64 = (y0..y1).flat_map(|sy| grey[(sy * w + x0) as usize..(sy * w + x1) as usize].iter()).map(|&p| p as u64).sum();
            out.pixels[((oy + y) * to_w as u64 + ox + x) as usize] = (sum / ((y1 - y0) * (x1 - x0))) as u8;
        }
    }
    out
}

/// Floyd–Steinberg to the panel's 16 greys (0, 17, … 255).
fn dither(mut f: GrayFrame) -> GrayFrame {
    let w = f.width as usize;
    let mut v: Vec<i32> = f.pixels.iter().map(|&p| p as i32 * 16).collect();
    for i in 0..v.len() {
        let (x, last_row) = (i % w, i + w >= v.len());
        let old = v[i].clamp(0, 255 * 16);
        let level = (old + 136) / 272 * 17;
        f.pixels[i] = level as u8;
        let e = old - level * 16;
        if x + 1 < w {
            v[i + 1] += e * 7 / 16;
        }
        if !last_row {
            if x > 0 {
                v[i + w - 1] += e * 3 / 16;
            }
            v[i + w] += e * 5 / 16;
            if x + 1 < w {
                v[i + w + 1] += e / 16;
            }
        }
    }
    f
}

fn encode_png(f: &GrayFrame) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, f.width, f.height);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let written = enc.write_header().and_then(|mut w| w.write_image_data(&f.pixels));
    if written.is_err() {
        out.clear();
    }
    out
}

/// A cached cover: an 8-bit grey PNG of exactly the cover size.
fn load_png(path: &Path) -> Option<GrayFrame> {
    let bytes = fs::read(path).ok()?;
    let mut r = png::Decoder::new(Cursor::new(&bytes[..])).read_info().ok()?;
    let info = r.info();
    if info.size() != (COVER_W, COVER_H) || info.color_type != png::ColorType::Grayscale || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let mut pixels = vec![0; r.output_buffer_size()?];
    r.next_frame(&mut pixels).ok()?;
    pixels.truncate((COVER_W * COVER_H) as usize);
    Some(GrayFrame { width: COVER_W, height: COVER_H, pixels })
}
