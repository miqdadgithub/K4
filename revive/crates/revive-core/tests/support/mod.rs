//! EPUB building blocks for tests (also used by revive-home's tests via `#[path]`).
#![allow(dead_code)]

/// A tiny 90×120 RGB JPEG: a white-to-navy gradient with a black box.
pub const JPEG: &[u8] = include_bytes!("../fixtures/cover.jpg");

/// A zip archive as EPUB writers make them; `deflate` entries use method 8.
pub fn zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for (name, data, deflate) in entries {
        let body = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
        let method: u16 = if *deflate { 8 } else { 0 };
        let offset = out.len() as u32;
        let sizes = [(body.len() as u32).to_le_bytes(), (data.len() as u32).to_le_bytes()].concat();
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0]);
        out.extend(method.to_le_bytes());
        out.extend([0; 8]); // time, date, crc
        out.extend(&sizes);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(&body);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0]);
        central.extend(method.to_le_bytes());
        central.extend([0; 8]);
        central.extend(&sizes);
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0; 12]); // extra, comment, disk, attributes
        central.extend(offset.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let (cd_offset, cd_size, n) = (out.len() as u32, central.len() as u32, entries.len() as u16);
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0; 4]);
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend(cd_size.to_le_bytes());
    out.extend(cd_offset.to_le_bytes());
    out.extend([0, 0]);
    out
}

pub fn container(opf: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="{opf}" media-type="application/oebps-package+xml"/></rootfiles></container>"#
    )
}

pub fn opf(meta: &str, items: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>T</dc:title>{meta}</metadata><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>{items}</manifest></package>"#
    )
}

/// A grey PNG of `w`×`h` filled with `grey`.
pub fn png(w: u32, h: u32, grey: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&vec![grey; (w * h) as usize]).unwrap();
    out
}

/// An EPUB whose OPF names `cover` (JPEG or PNG bytes) as its cover.
pub fn epub(cover: &[u8]) -> Vec<u8> {
    let (href, media) = if cover.starts_with(b"\x89PNG") { ("cover.png", "image/png") } else { ("cover.jpg", "image/jpeg") };
    let items = format!(r#"<item id="c" href="{href}" media-type="{media}"/>"#);
    zip(&[
        ("mimetype", b"application/epub+zip", false),
        ("META-INF/container.xml", container("OEBPS/content.opf").as_bytes(), true),
        ("OEBPS/content.opf", opf(r#"<meta name="cover" content="c"/>"#, &items).as_bytes(), true),
        (&format!("OEBPS/{href}"), cover, false),
    ])
}

/// A KOReader folder in `dir` whose `luajit` "draws" a page 1 wide and 2 high, black over
/// white, for `$REVIVE_BOOK`; books named broken, short and silent go wrong.
#[allow(dead_code)]
pub fn fake_koreader(dir: &std::path::Path) -> std::path::PathBuf {
    let k = dir.join("koreader");
    std::fs::create_dir_all(&k).unwrap();
    let luajit = k.join("luajit");
    let script = r#"#!/bin/sh
echo "warning: repairing PDF document"
[ "$1" = -e ] && [ "$PWD" -ef "$(dirname "$0")" ] || exit 1
case "$REVIVE_BOOK" in
    *broken*) printf 'P5\n1 2\n255\n\000\377'; exit 1 ;;
    *short*) printf 'P5\n1 2\n255\n\000' ;;
    *silent*) ;;
    *) printf 'P5\n1 2\n255\n\000\377' ;;
esac
"#;
    std::fs::write(&luajit, script).unwrap();
    std::fs::set_permissions(&luajit, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    k
}
