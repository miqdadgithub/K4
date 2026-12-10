/// 8-bit greyscale frame: 0 = black, 255 = white.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl GrayFrame {
    pub fn new(w: u32, h: u32, fill: u8) -> Self {
        GrayFrame { width: w, height: h, pixels: vec![fill; w as usize * h as usize] }
    }

    pub fn get(&self, x: u32, y: u32) -> u8 {
        self.pixels[y as usize * self.width as usize + x as usize]
    }

    pub fn set(&mut self, x: u32, y: u32, v: u8) {
        let w = self.width as usize;
        self.pixels[y as usize * w + x as usize] = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn frame_get_set() {
        let mut f = GrayFrame::new(4, 3, 255);
        assert_eq!(f.pixels.len(), 12);
        f.set(2, 1, 7);
        assert_eq!(f.get(2, 1), 7);
        assert_eq!(f.get(0, 0), 255);
    }
}
