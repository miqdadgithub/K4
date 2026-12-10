use k4_platform::GrayFrame;
use std::{fs::File, io, io::BufWriter, path::Path};

/// Writes the frame as an 8-bit greyscale PNG.
pub fn save_png(frame: &GrayFrame, path: &Path) -> io::Result<()> {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), frame.width, frame.height);
    enc.set_color(png::ColorType::Grayscale);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(io::Error::other)?;
    w.write_image_data(&frame.pixels).map_err(io::Error::other)?;
    w.finish().map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn writes_png_signature() {
        let p = std::env::temp_dir().join(format!("ink-ui-test-{}.png", std::process::id()));
        save_png(&GrayFrame::new(4, 3, 128), &p).unwrap();
        let b = std::fs::read(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(&b[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    }
}
