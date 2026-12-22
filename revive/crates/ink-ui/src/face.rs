//! One font file, read letter by letter: only what is drawn gets outlined, so a font costs
//! memory for the letters in use, not for the 65 000 in the file.
use ab_glyph_rasterizer::{point, Point, Rasterizer};
use ttf_parser::{GlyphId, OutlineBuilder};

pub(crate) struct Face(ttf_parser::Face<'static>);

/// Coverage bitmap of a letter. `xmin` is its left edge from the pen, `ymin` its bottom edge
/// above the baseline.
#[derive(Clone, Default)]
pub(crate) struct Bitmap {
    pub xmin: i32,
    pub ymin: i32,
    pub width: usize,
    pub height: usize,
    pub coverage: Vec<u8>,
}

impl Face {
    pub fn parse(file: &'static [u8]) -> Option<Face> {
        ttf_parser::Face::parse(file, 0).ok().map(Face)
    }

    pub fn has(&self, c: char) -> bool {
        self.0.glyph_index(c).is_some()
    }

    fn scale(&self, size: f32) -> f32 {
        size / self.0.units_per_em() as f32
    }

    /// A letter the font lacks is its glyph 0, the empty box.
    fn glyph(&self, c: char) -> GlyphId {
        self.0.glyph_index(c).unwrap_or(GlyphId(0))
    }

    pub fn advance(&self, c: char, size: f32) -> f32 {
        self.0.glyph_hor_advance(self.glyph(c)).unwrap_or(0) as f32 * self.scale(size)
    }

    pub fn draw(&self, c: char, size: f32) -> Bitmap {
        let (id, scale) = (self.glyph(c), self.scale(size));
        let Some(b) = self.0.glyph_bounding_box(id) else { return Bitmap::default() };
        let (x0, y0) = ((b.x_min as f32 * scale).floor(), (b.y_min as f32 * scale).floor());
        let (x1, y1) = ((b.x_max as f32 * scale).ceil(), (b.y_max as f32 * scale).ceil());
        let (width, height) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut pen = Pen { to: Rasterizer::new(width, height), scale, left: x0, top: y1, start: point(0.0, 0.0), at: point(0.0, 0.0) };
        self.0.outline_glyph(id, &mut pen);
        let mut coverage = vec![0; width * height];
        pen.to.for_each_pixel(|i, a| coverage[i] = (a * 255.0).round().clamp(0.0, 255.0) as u8);
        Bitmap { xmin: x0 as i32, ymin: y0 as i32, width, height, coverage }
    }
}

impl Bitmap {
    /// The same letter with strokes `by` pixels wider, for fonts that have no bold.
    pub fn bolder(self, by: usize) -> Bitmap {
        let width = self.width + by;
        let mut coverage = vec![0u8; width * self.height];
        for (row, old) in coverage.chunks_exact_mut(width.max(1)).zip(self.coverage.chunks_exact(self.width.max(1))) {
            for (x, &c) in old.iter().enumerate() {
                for to in &mut row[x..=x + by] {
                    *to = c.max(*to);
                }
            }
        }
        Bitmap { width, coverage, ..self }
    }
}

/// Draws a font's outline, in font units with y up, into the bitmap.
struct Pen {
    to: Rasterizer,
    scale: f32,
    left: f32,
    top: f32,
    start: Point,
    at: Point,
}

impl Pen {
    fn p(&self, x: f32, y: f32) -> Point {
        point(x * self.scale - self.left, self.top - y * self.scale)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.p(x, y);
        self.at = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.to.draw_line(self.at, p);
        self.at = p;
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, p) = (self.p(x1, y1), self.p(x, y));
        self.to.draw_quad(self.at, a, p);
        self.at = p;
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        self.to.draw_cubic(self.at, a, b, p);
        self.at = p;
    }
    fn close(&mut self) {
        self.to.draw_line(self.at, self.start);
        self.at = self.start;
    }
}
