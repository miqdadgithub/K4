//! A Markdown file laid out on drawing sheets: lines of text, boxes to tick, tables, code
//! and pictures, all measured once so turning a sheet only has to draw it.
use ink_ui::text::pieces;
use ink_ui::{Canvas, Fonts, TextStyle, Weight};
use k4_platform::Rect;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use revive_core::covers::picture_size;
use std::path::{Path, PathBuf};

/// The greys of a sheet.
pub struct Look {
    pub paper: u8,
    pub ink: u8,
    /// Quotes, rules and labels.
    pub soft: u8,
    pub grid: u8,
    /// Behind code.
    pub shade: u8,
}

pub const PAPER: Look = Look { paper: 255, ink: 0, soft: 68, grid: 238, shade: 221 };
pub const NIGHT: Look = Look { paper: 17, ink: 255, soft: 187, grid: 51, shade: 68 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ink,
    Soft,
    Shade,
}

impl Look {
    fn grey(&self, tone: Tone) -> u8 {
        match tone {
            Tone::Ink => self.ink,
            Tone::Soft => self.soft,
            Tone::Shade => self.shade,
        }
    }
}

/// How a run of letters looks. Italics are underlined, as on a typewriter: the fonts have none.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    weight: Weight,
    under: bool,
    struck: bool,
}

/// One thing on a line; places count from the line's left end and top.
#[derive(Debug, PartialEq)]
pub enum Part {
    /// `y` is the baseline.
    Text { x: i32, y: i32, w: i32, text: String, weight: Weight, size: f32, tone: Tone, under: bool, struck: bool },
    /// A box to tick; `at` is where its `[ ]` stands in the file.
    Tick { r: Rect, done: bool, at: usize },
    Bar(Rect, Tone),
    Picture(Rect, PathBuf),
}

#[derive(Debug, Default)]
pub struct Line {
    /// Its place in the file: about where its text starts, and more for each line.
    pub at: usize,
    pub h: i32,
    pub parts: Vec<Part>,
    /// Empty space, left out at the top of a sheet.
    gap: bool,
    /// Stays on one sheet with the line after it.
    keep: bool,
    /// Arabic: placed from the right.
    from_right: bool,
}

pub struct Head {
    pub level: usize,
    pub title: String,
    pub line: usize,
}

#[derive(Default)]
pub struct Sheets {
    pub lines: Vec<Line>,
    pub heads: Vec<Head>,
    /// The first line of each sheet; at least one.
    pub starts: Vec<usize>,
}

impl Sheets {
    /// The lines of sheet `n`.
    pub fn lines_of(&self, n: usize) -> std::ops::Range<usize> {
        self.starts[n]..self.starts.get(n + 1).copied().unwrap_or(self.lines.len())
    }

    /// The sheet that `line` is on.
    pub fn sheet_of(&self, line: usize) -> usize {
        self.starts.partition_point(|&s| s <= line).saturating_sub(1)
    }

    /// The sheet that shows place `at` of the file.
    pub fn sheet_at(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s == 0 || self.lines.get(s).is_some_and(|l| l.at <= at)).saturating_sub(1)
    }

    /// Every box to tick: its line, and whether it is ticked.
    pub fn ticks(&self) -> impl Iterator<Item = (usize, bool)> + '_ {
        self.lines.iter().enumerate().flat_map(|(i, l)| l.parts.iter().filter_map(move |p| if let Part::Tick { done, .. } = p { Some((i, *done)) } else { None }))
    }
}

struct Span {
    pen: Pen,
    text: String,
}

/// What stands around the text being read, outermost first.
enum Around {
    /// The next number, if it counts.
    List(Option<u64>),
    Item,
    Quote,
}

enum Marker {
    Bullet,
    Number(String),
    Tick { done: bool, at: usize },
}

struct Press<'a> {
    f: &'a Fonts,
    folder: &'a Path,
    size: f32,
    w: i32,
    h: i32,
    out: Sheets,
    spans: Vec<Span>,
    bold: usize,
    slant: usize,
    struck: usize,
    /// Where the block being read starts in the file, and how many of its letters are laid out.
    at: usize,
    laid: usize,
    from_right: bool,
    around: Vec<Around>,
    marker: Option<Marker>,
    head: Option<usize>,
    /// The language and text of the code being read.
    code: Option<(String, String)>,
    /// Rows of cells; the first row is the head.
    table: Option<Vec<Vec<Vec<Span>>>>,
    /// The file of the picture being read; its description is not shown if there is one.
    picture: Option<(String, usize, usize)>,
    /// Inside the settings block at the top of the file.
    skip: bool,
}

/// `text`, a Markdown file in `folder`, on sheets of `w`×`h` with letters of `size`.
pub fn lay_out(text: &str, folder: &Path, f: &Fonts, size: f32, w: i32, h: i32) -> Sheets {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut p = Press {
        f,
        folder,
        size,
        w,
        h,
        out: Sheets::default(),
        spans: Vec::new(),
        bold: 0,
        slant: 0,
        struck: 0,
        at: 0,
        laid: 0,
        from_right: false,
        around: Vec::new(),
        marker: None,
        head: None,
        code: None,
        table: None,
        picture: None,
        skip: false,
    };
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        p.read(event, range.start);
    }
    p.out.starts = sheets(&p.out.lines, h);
    p.out
}

/// Fills one sheet after the other.
fn sheets(lines: &[Line], h: i32) -> Vec<usize> {
    let first = |from: usize| (from..lines.len()).find(|&i| !lines[i].gap);
    let mut starts = vec![first(0).unwrap_or(0)];
    let (mut used, mut i) = (0, starts[0]);
    while i < lines.len() {
        used += lines[i].h;
        let start = starts[starts.len() - 1];
        if used > h && i > start && !lines[i].gap {
            // What belongs together moves to the next sheet together.
            let whole = (start + 1..=i).rev().find(|&b| !lines[b - 1].keep).unwrap_or(i);
            let Some(next) = first(whole) else { break };
            starts.push(next);
            (used, i) = (0, next);
        } else {
            i += 1;
        }
    }
    starts
}

fn is_arabic(text: &str) -> Option<bool> {
    text.chars().find(|c| c.is_alphabetic()).map(|c| matches!(c, '\u{600}'..='\u{6ff}'))
}

impl Press<'_> {
    fn read(&mut self, event: Event, at: usize) {
        match event {
            Event::Start(tag) => self.start(tag, at),
            Event::End(tag) => self.end(tag),
            _ if self.skip => {}
            Event::Text(t) => match &mut self.code {
                Some((_, code)) => code.push_str(&t),
                None => self.span(&t, false),
            },
            Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => self.span(&t, true),
            Event::SoftBreak => self.span(" ", false),
            Event::HardBreak => self.span("\n", false),
            // Other HTML is not shown.
            Event::Html(t) | Event::InlineHtml(t) if t.to_ascii_lowercase().starts_with("<br") => self.span("\n", false),
            Event::Rule => {
                self.gap(0.9);
                self.begin(at);
                self.push(Line { h: 2, parts: vec![Part::Bar(Rect { x: 0, y: 0, w: self.w, h: 2 }, Tone::Soft)], ..Default::default() });
                self.gap(0.9);
            }
            Event::TaskListMarker(done) => self.marker = Some(Marker::Tick { done, at }),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, at: usize) {
        match tag {
            Tag::Paragraph => self.begin(at),
            Tag::Heading { level, .. } => {
                self.begin(at);
                self.gap(if level <= HeadingLevel::H2 { 1.1 } else { 0.8 });
                self.head = Some(level as usize);
            }
            Tag::BlockQuote(_) => self.around.push(Around::Quote),
            Tag::CodeBlock(kind) => {
                self.flush();
                self.begin(at);
                let lang = if let CodeBlockKind::Fenced(l) = kind { l.to_string() } else { String::new() };
                self.code = Some((lang, String::new()));
            }
            Tag::List(first) => {
                self.flush();
                self.gap(0.2);
                self.around.push(Around::List(first));
            }
            Tag::Item => {
                self.begin(at);
                self.marker = Some(match self.around.last_mut() {
                    Some(Around::List(Some(n))) => {
                        *n += 1;
                        Marker::Number(format!("{}.", *n - 1))
                    }
                    _ => Marker::Bullet,
                });
                self.around.push(Around::Item);
            }
            Tag::Table(_) => {
                self.begin(at);
                self.table = Some(Vec::new());
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some(t) = &mut self.table {
                    t.push(Vec::new());
                }
            }
            Tag::Strong => self.bold += 1,
            Tag::Emphasis => self.slant += 1,
            Tag::Strikethrough => self.struck += 1,
            Tag::Image { dest_url, .. } => self.picture = Some((dest_url.to_string(), self.spans.len(), at)),
            Tag::MetadataBlock(_) => self.skip = true,
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                self.flush();
                self.gap(0.6);
            }
            TagEnd::Heading(_) => {
                self.flush();
                self.head = None;
                self.gap(0.5);
            }
            TagEnd::BlockQuote(_) => {
                self.out.lines.pop_if(|l| l.gap);
                self.around.pop();
                self.gap(0.6);
            }
            TagEnd::CodeBlock => {
                if let Some((_, code)) = self.code.take() {
                    self.code_block(&code);
                    self.gap(0.7);
                }
            }
            TagEnd::List(_) => {
                self.around.pop();
                self.gap(if self.around.is_empty() { 0.6 } else { 0.2 });
            }
            TagEnd::Item => {
                self.flush();
                self.marker = None;
                self.around.pop();
                self.gap(0.2);
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.spans);
                if let Some(row) = self.table.as_mut().and_then(|t| t.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                if let Some(rows) = self.table.take() {
                    self.table(rows);
                    self.gap(0.7);
                }
            }
            TagEnd::Strong => self.bold -= 1,
            TagEnd::Emphasis => self.slant -= 1,
            TagEnd::Strikethrough => self.struck -= 1,
            TagEnd::Image => self.picture(),
            TagEnd::MetadataBlock(_) => self.skip = false,
            _ => {}
        }
    }

    fn span(&mut self, text: &str, code: bool) {
        let weight = if code {
            Weight::Code
        } else if self.bold > 0 || self.head.is_some() {
            Weight::Bold
        } else {
            Weight::Regular
        };
        self.spans.push(Span { pen: Pen { weight, under: self.slant > 0, struck: self.struck > 0 }, text: text.into() });
    }

    fn begin(&mut self, at: usize) {
        (self.at, self.laid) = (at, 0);
    }

    /// Adds a line, with the bars of the quotes it is in.
    fn push(&mut self, mut line: Line) {
        line.at = self.at + self.laid;
        self.laid += line.parts.iter().map(|p| if let Part::Text { text, .. } = p { text.chars().count() } else { 0 }).sum::<usize>();
        let mut x = 0;
        for a in &self.around {
            if let Around::Quote = a {
                line.parts.push(Part::Bar(Rect { x, y: 0, w: 3, h: line.h }, Tone::Soft));
            }
            x += self.step(a);
        }
        self.out.lines.push(line);
    }

    /// Empty space of `lines` text sizes, unless there is as much already.
    fn gap(&mut self, lines: f32) {
        let h = (self.size * lines) as i32;
        match self.out.lines.last_mut() {
            None => {}
            Some(l) if l.gap => {
                let more = (h - l.h).max(0);
                l.h += more;
                for p in &mut l.parts {
                    if let Part::Bar(r, _) = p {
                        r.h += more;
                    }
                }
            }
            Some(l) => {
                let (keep, from_right) = (l.keep, l.from_right);
                self.push(Line { h, gap: true, keep, from_right, ..Default::default() });
            }
        }
    }

    fn step(&self, a: &Around) -> i32 {
        (self.size * match a {
            Around::List(_) => 0.0,
            Around::Item => 1.5,
            Around::Quote => 0.8,
        }) as i32
    }

    /// How far in the text starts.
    fn indent(&self) -> i32 {
        self.around.iter().map(|a| self.step(a)).sum::<i32>().min(self.w / 2)
    }

    /// Lays out the text read so far as a paragraph, a heading or a list item.
    fn flush(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        let all: String = spans.iter().map(|s| s.text.as_str()).collect();
        if all.trim().is_empty() && self.marker.is_none() {
            return;
        }
        self.from_right = is_arabic(&all).unwrap_or(self.from_right);
        let size = self.size * match self.head {
            Some(1) => 1.6,
            Some(2) => 1.3,
            Some(3) => 1.1,
            _ => 1.0,
        };
        let quoted = self.around.iter().any(|a| matches!(a, Around::Quote));
        let (tone, x) = (if quoted { Tone::Soft } else { Tone::Ink }, self.indent());
        let h = (size * if self.head.is_some() { 1.25 } else { 1.42 }).round() as i32;
        let y = (h as f32 / 2.0 + size * 0.36).round() as i32;
        if let Some(level) = self.head {
            self.out.heads.push(Head { level, title: all.trim().replace('\n', " "), line: self.out.lines.len() });
        }
        let marker = self.marker.take();
        for (i, runs) in self.flow(&spans, self.w - x, size).into_iter().enumerate() {
            let mut parts = runs_to_parts(runs, x, y, size, tone);
            if i == 0 {
                parts.extend(self.mark(&marker, x, y, h));
            }
            self.push(Line { h, parts, keep: self.head.is_some(), from_right: self.from_right, ..Default::default() });
        }
        if let Some(level @ 1..=2) = self.head {
            let rule = |y, h| Part::Bar(Rect { x: 0, y, w: self.w, h }, Tone::Ink);
            let parts = if level == 1 { vec![rule(6, 3), rule(11, 1)] } else { vec![rule(5, 1)] };
            self.push(Line { h: if level == 1 { 12 } else { 6 }, parts, keep: true, ..Default::default() });
        }
    }

    /// The bullet, number or box in front of a list item whose text starts at `x`.
    fn mark(&self, marker: &Option<Marker>, x: i32, y: i32, h: i32) -> Option<Part> {
        let left = x - self.step(&Around::Item);
        let s = self.size;
        Some(match marker.as_ref()? {
            Marker::Bullet => {
                let b = (s * 0.28) as i32;
                Part::Bar(Rect { x: left + (s * 0.7) as i32, y: (h - b) / 2, w: b, h: b }, Tone::Ink)
            }
            Marker::Number(n) => {
                let style = TextStyle { weight: Weight::Bold, size: s, grey: 0 };
                let w = self.f.measure(&style, n);
                Part::Text { x: (x - w - (s * 0.35) as i32).max(0), y, w, text: n.clone(), weight: Weight::Bold, size: s, tone: Tone::Ink, under: false, struck: false }
            }
            Marker::Tick { done, at } => {
                let b = (s * 0.9) as i32;
                Part::Tick { r: Rect { x: left + (s * 0.25) as i32, y: (h - b) / 2, w: b, h: b }, done: *done, at: *at }
            }
        })
    }

    /// `spans` broken into lines at most `w` wide.
    fn flow(&self, spans: &[Span], w: i32, size: f32) -> Vec<Vec<Run>> {
        let mut flow = Flow { f: self.f, size, w: w as f32, from_right: self.from_right, lines: vec![Vec::new()], pen: 0.0, word: Vec::new(), space: false };
        for span in spans {
            if span.text == "\n" {
                flow.place();
                flow.new_line();
                continue;
            }
            for p in pieces(&span.text) {
                if p.breaks {
                    let empty = flow.word.is_empty();
                    flow.place();
                    flow.space = p.space || (empty && flow.space);
                }
                if !p.text.is_empty() {
                    flow.word.push((span.pen, p.text, flow.width(span.pen, p.text)));
                }
            }
        }
        flow.place();
        flow.lines
    }

    fn code_block(&mut self, code: &str) {
        let x = self.indent();
        let pad = 10;
        let room = (self.w - x - 2 * pad) as f32;
        let code = code.trim_end().replace('\t', "    ");
        let width = |size: f32, l: &str| self.f.width(&TextStyle { weight: Weight::Code, size, grey: 0 }, l);
        let full = (self.size * 0.86).round();
        let widest = code.lines().map(|l| width(full, l)).fold(1.0, f32::max);
        // Drawings made of letters stay whole, in smaller letters; other long lines are broken.
        let whole = (full * room / widest).floor();
        let size = if widest <= room { full } else if whole >= 11.0 { whole } else { (full * 0.85).round() };
        let h = (size * 1.3).round() as i32;
        let y = (h as f32 / 2.0 + size * 0.36).round() as i32;
        let mut lines: Vec<String> = Vec::new();
        for l in code.lines() {
            let mut rest = l;
            while width(size, rest) > room {
                let mut used = 0.0;
                let cut = rest.char_indices().find(|&(i, c)| {
                    used += width(size, c.encode_utf8(&mut [0; 4]));
                    used > room && i > 0
                });
                let Some((cut, _)) = cut else { break };
                lines.push(rest[..cut].into());
                rest = &rest[cut..];
            }
            lines.push(rest.into());
        }
        let shade = |h| Part::Bar(Rect { x, y: 0, w: self.w - x, h }, Tone::Shade);
        let whole = lines.len() as i32 * h + 16 <= self.h;
        let mut out = vec![Line { h: 8, parts: vec![shade(8)], keep: true, ..Default::default() }];
        for text in lines {
            let mut parts = vec![shade(h)];
            if !text.trim().is_empty() {
                parts.push(Part::Text { x: x + pad, y, w: 0, text, weight: Weight::Code, size, tone: Tone::Ink, under: false, struck: false });
            }
            out.push(Line { h, parts, keep: whole, ..Default::default() });
        }
        out.push(Line { h: 8, parts: vec![shade(8)], ..Default::default() });
        for l in out {
            self.push(l);
        }
    }

    fn table(&mut self, mut rows: Vec<Vec<Vec<Span>>>) {
        let x = self.indent();
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0) as i32;
        if columns == 0 {
            return;
        }
        for cell in rows[0].iter_mut().flatten() {
            cell.pen.weight = Weight::Bold;
        }
        self.from_right = rows.iter().flatten().flatten().find_map(|s| is_arabic(&s.text)).unwrap_or(false);
        let size = (self.size * 0.86).round();
        let (pad, lh) = (8, (size * 1.35).round() as i32);
        let y = (lh as f32 / 2.0 + size * 0.36).round() as i32;
        let natural: Vec<i32> = (0..columns as usize)
            .map(|c| rows.iter().filter_map(|r| r.get(c)).flat_map(|cell| self.flow(cell, 100_000, size)).map(|l| line_width(&l)).max().unwrap_or(0) + 1)
            .collect();
        let widths = share(&natural, self.w - x - columns * 2 * pad - 1);
        let total = widths.iter().map(|w| w + 2 * pad).sum::<i32>() + 1;
        for (n, row) in rows.iter().enumerate() {
            let cells: Vec<_> = row.iter().zip(&widths).map(|(cell, &w)| self.flow(cell, w, size)).collect();
            let h = cells.iter().map(Vec::len).max().unwrap_or(1) as i32 * lh + 2 * 5;
            if h > self.h {
                // Too tall for a sheet: its cells one under the other.
                for cell in std::mem::take(&mut rows[n]) {
                    self.spans = cell;
                    self.flush();
                }
                return self.table_rest(rows, n + 1);
            }
            let mut parts = Vec::new();
            if n == 0 {
                parts.push(Part::Bar(Rect { x, y: 0, w: total, h }, Tone::Shade));
                parts.push(Part::Bar(Rect { x, y: 0, w: total, h: 1 }, Tone::Ink));
            }
            parts.push(Part::Bar(Rect { x, y: h - 1, w: total, h: if n == 0 { 2 } else { 1 } }, Tone::Ink));
            let mut left = x;
            for (cell, w) in cells.into_iter().zip(&widths) {
                parts.push(Part::Bar(Rect { x: left, y: 0, w: 1, h }, Tone::Ink));
                for (i, runs) in cell.into_iter().enumerate() {
                    parts.extend(runs_to_parts(runs, left + pad, 5 + i as i32 * lh + y, size, Tone::Ink));
                }
                left += w + 2 * pad;
            }
            parts.push(Part::Bar(Rect { x: x + total - 1, y: 0, w: 1, h }, Tone::Ink));
            self.push(Line { h, parts, keep: n == 0, from_right: self.from_right, ..Default::default() });
        }
    }

    /// The rows from `n` on, after one that was too tall.
    fn table_rest(&mut self, mut rows: Vec<Vec<Vec<Span>>>, n: usize) {
        self.gap(0.4);
        rows.drain(..n);
        for cell in rows.into_iter().flatten() {
            self.spans = cell;
            self.flush();
        }
    }

    fn picture(&mut self) {
        let Some((url, before, at)) = self.picture.take() else { return };
        let file = self.folder.join(url.replace("%20", " "));
        // Only pictures beside the text or in folders under it.
        let near = !url.contains("..") && !url.starts_with('/');
        let size = if near && self.table.is_none() { picture_size(&file) } else { None };
        let Some((w, h)) = size else { return };
        self.spans.truncate(before);
        self.flush();
        self.begin(at);
        let x = self.indent();
        let room = ((self.w - x) as f32, self.h as f32);
        let scale = (room.0 / w as f32).min(room.1 / h as f32).min(1.0);
        let r = Rect { x: 0, y: 0, w: ((w as f32 * scale) as i32).max(1), h: ((h as f32 * scale) as i32).max(1) };
        let r = Rect { x: x + (self.w - x - r.w) / 2, ..r };
        self.push(Line { h: r.h, parts: vec![Part::Picture(r, file)], ..Default::default() });
        self.gap(0.4);
    }
}

/// Column widths: `natural` if they fit in `room`; else the wide ones share what the narrow
/// ones leave.
fn share(natural: &[i32], room: i32) -> Vec<i32> {
    let mut widths = natural.to_vec();
    let mut wide: Vec<usize> = (0..natural.len()).collect();
    let mut left = room;
    while !wide.is_empty() {
        let each = (left / wide.len() as i32).max(10);
        let (fit, still): (Vec<usize>, Vec<usize>) = wide.iter().partition(|&&i| natural[i] <= each);
        if fit.is_empty() {
            for i in still {
                widths[i] = each;
            }
            break;
        }
        left -= fit.iter().map(|&i| natural[i]).sum::<i32>();
        wide = still;
    }
    widths
}

/// Letters of one look on a line.
struct Run {
    x: f32,
    w: f32,
    pen: Pen,
    text: String,
}

fn line_width(line: &[Run]) -> i32 {
    line.last().map_or(0, |r| (r.x + r.w).ceil() as i32)
}

fn letter_size(pen: Pen, size: f32) -> f32 {
    if pen.weight == Weight::Code { size * 0.92 } else { size }
}

fn runs_to_parts(runs: Vec<Run>, x: i32, y: i32, size: f32, tone: Tone) -> Vec<Part> {
    let part = |r: Run| Part::Text {
        x: x + r.x.round() as i32,
        y,
        w: r.w.round() as i32,
        text: r.text,
        weight: r.pen.weight,
        size: letter_size(r.pen, size),
        tone,
        under: r.pen.under,
        struck: r.pen.struck,
    };
    runs.into_iter().map(part).collect()
}

/// Puts words on lines.
struct Flow<'a> {
    f: &'a Fonts,
    size: f32,
    w: f32,
    from_right: bool,
    lines: Vec<Vec<Run>>,
    pen: f32,
    /// The word being read; its parts may look different (`**bold**ly`).
    word: Vec<(Pen, &'a str, f32)>,
    /// A space stands before it.
    space: bool,
}

impl Flow<'_> {
    fn width(&self, pen: Pen, text: &str) -> f32 {
        self.f.width(&TextStyle { weight: pen.weight, size: letter_size(pen, self.size), grey: 0 }, text)
    }

    fn new_line(&mut self) {
        self.lines.push(Vec::new());
        (self.pen, self.space) = (0.0, false);
    }

    fn place(&mut self) {
        let mut word = std::mem::take(&mut self.word);
        let Some((first, ..)) = word.first() else { return };
        let w: f32 = word.iter().map(|w| w.2).sum();
        let last = self.lines.last().and_then(|l| l.last()).map(|r| r.pen);
        // Between two looks the space is that of normal text.
        let pen = if last == Some(*first) { *first } else { Pen { weight: Weight::Regular, ..*first } };
        let mut gap = if self.space && self.pen > 0.0 { self.width(pen, " ") } else { 0.0 };
        if self.pen > 0.0 && self.pen + gap + w > self.w {
            self.new_line();
            gap = 0.0;
        }
        if w > self.w {
            // Longer than a line (an address): broken anywhere.
            let letters = word.iter().flat_map(|&(pen, t, _)| t.char_indices().map(move |(i, c)| (pen, &t[i..i + c.len_utf8()])));
            word = letters.map(|(pen, t)| (pen, t, self.width(pen, t))).collect();
        }
        for &(pen, text, w) in &word {
            if self.pen > 0.0 && self.pen + gap + w > self.w {
                self.new_line();
                gap = 0.0;
            }
            let (x, from_right) = (self.pen + gap, self.from_right);
            let line = self.lines.last_mut().expect("never empty");
            match line.last_mut() {
                Some(run) if run.pen == pen => {
                    if gap > 0.0 {
                        run.text.push(' ');
                    }
                    run.text.push_str(text);
                    run.w = x + w - run.x;
                }
                // The mark says which way a line runs that starts with the other script.
                _ => line.push(Run { x, w, pen, text: if from_right { format!("\u{200f}{text}") } else { text.into() } }),
            }
            self.pen = x + w;
            gap = 0.0;
        }
        self.space = false;
        // The same memory for the next word.
        word.clear();
        self.word = word;
    }
}

/// Draws `line` with its left end and top at `at`, `w` being the width of the sheet's text.
/// `chosen`: the cursor is on its box. Pictures are the caller's.
pub fn draw_line(c: &mut Canvas, f: &Fonts, line: &Line, at: (i32, i32), w: i32, look: &Look, chosen: bool, dark: u8) {
    // Mirrored, places count from the right end of the canvas: the same distance in.
    c.mirrored = line.from_right;
    let x0 = if line.from_right { c.frame.width as i32 - at.0 - w } else { at.0 };
    let place = |r: Rect| Rect { x: x0 + r.x, y: at.1 + r.y, ..r };
    for part in &line.parts {
        match part {
            Part::Text { x, y, w, text, weight, size, tone, under, struck } => {
                let grey = look.grey(*tone);
                f.draw(c, &TextStyle { weight: *weight, size: *size, grey }, x0 + x, at.1 + y, text, dark);
                for (on, up) in [(*under, -3), (*struck, (*size * 0.3) as i32)] {
                    if on {
                        c.fill_rect(Rect { x: x0 + x, y: at.1 + y - up, w: *w, h: 1 }, grey);
                    }
                }
            }
            Part::Bar(r, tone) => c.fill_rect(place(*r), look.grey(*tone)),
            Part::Tick { r, done, .. } => {
                let r = place(*r);
                if chosen {
                    c.stroke_rect(Rect { x: r.x - 7, y: r.y - 7, w: r.w + 14, h: r.h + 14 }, 4, look.ink);
                }
                c.fill_rect(r, look.paper);
                c.stroke_rect(r, 2, look.ink);
                if *done {
                    c.fill_rect(Rect { x: r.x + 5, y: r.y + 5, w: r.w - 10, h: r.h - 10 }, look.ink);
                }
            }
            Part::Picture(..) => {}
        }
    }
    c.mirrored = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_ui::Family;

    const HARD: &str = "# Hard *things* and `code`\n\nText with **bold**, ~~struck~~ and https://example.com/a/very/long/path/that/does/not/fit/on/one/line/at/all/because/it/never/ends.\n\n\
        - First\n  - Nested one that is long enough to need a second line of its own here\n    1. Deep\n- [ ] A box\n  - [x] A box inside\n\n> A quote\n>\n> - and a list\n\n\
        | Sign | What to do when you see it on the road |\n|---|---|\n| Stop | Look left, right and left again, then go when the road is free of cars |\n\n\
        ```\na line of code that is much too long to fit on a single line of the sheet, so that it has to be broken somewhere, it does not matter where\n```\n\n\
        هذا نص **مهم** عن القيادة في المدينة، وفيه كلمة Kindle في وسطه ورقم 2026 أيضا.\n\n---\n\nEnd.\n";

    fn laid(text: &str, size: f32) -> Sheets {
        lay_out(text, Path::new("/"), &Fonts::embedded(), size, 524, 690)
    }

    fn words(l: &Line) -> String {
        l.parts.iter().filter_map(|p| if let Part::Text { text, .. } = p { Some(text.as_str()) } else { None }).collect()
    }

    #[test]
    fn nothing_leaves_the_sheet() {
        let f = Fonts::embedded();
        for family in Family::ALL {
            f.set_family(family);
            for size in [19.0, 22.0, 27.0] {
                let text = HARD.repeat(6);
                let d = lay_out(&text, Path::new("/"), &f, size, 524, 690);
                for n in 0..d.starts.len() {
                    let lines = &d.lines[d.lines_of(n)];
                    let used: i32 = lines.iter().map(|l| l.h).sum();
                    let empty: i32 = lines.iter().rev().take_while(|l| l.gap).map(|l| l.h).sum();
                    assert!(used - empty <= 690, "{family:?} {size}: sheet {n} is {used} high");
                }
                for p in d.lines.iter().flat_map(|l| &l.parts) {
                    let (x, end) = match p {
                        Part::Text { x, w, .. } => (*x, x + w),
                        Part::Bar(r, _) | Part::Picture(r, _) | Part::Tick { r, .. } => (r.x, r.x + r.w),
                    };
                    assert!(x >= 0 && end <= 525, "{family:?} {size}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn every_sheet_opens_again_at_its_place() {
        // One paragraph over several sheets, then everything else.
        let text = format!("{}\n\n{}", "many words in one long paragraph ".repeat(300), HARD.repeat(8));
        let d = laid(&text, 22.0);
        assert!(d.starts.len() > 6);
        for (n, &s) in d.starts.iter().enumerate() {
            assert_eq!(d.sheet_at(d.lines[s].at), n);
            assert_eq!(d.sheet_of(s), n);
        }
        assert!(d.lines.is_sorted_by_key(|l| l.at));
        assert!(d.lines.last().unwrap().at <= text.len());
    }

    #[test]
    fn a_heading_stays_with_its_text_and_a_drawing_whole() {
        let art = format!("```\n{}```\n\n", "| box |\n".repeat(12));
        let d = laid(&format!("Some text.\n\n## Head\n\n{art}").repeat(9), 22.0);
        for &s in &d.starts[1..] {
            assert!(!d.lines[s - 1].keep, "cut after {:?}", words(&d.lines[s - 1]));
        }
        assert_eq!(d.heads.len(), 9);
        assert_eq!((d.heads[8].level, d.heads[8].title.as_str()), (2, "Head"));
    }

    #[test]
    fn boxes_point_into_the_file() {
        let text = "é\n\n- [ ] one\n- [x] two\n  1. [X] three\n";
        let d = laid(text, 22.0);
        let at: Vec<&str> = d.lines.iter().flat_map(|l| &l.parts).filter_map(|p| if let Part::Tick { at, .. } = p { Some(&text[*at..at + 3]) } else { None }).collect();
        assert_eq!(at, ["[ ]", "[x]", "[X]"]);
        assert_eq!(d.ticks().map(|t| t.1).collect::<Vec<_>>(), [false, true, true]);
    }

    #[test]
    fn looks_change_inside_a_word_without_a_space() {
        let d = laid("**bold**ly `x` done", 22.0);
        let Part::Text { x: a, w, .. } = &d.lines[0].parts[0] else { panic!() };
        let Part::Text { x: b, text, .. } = &d.lines[0].parts[1] else { panic!() };
        assert!((a + w - b).abs() <= 1, "no gap between them");
        assert_eq!(text, "ly");
        assert!(d.lines[0].parts.len() == 4 && !d.lines[0].from_right);
    }

    #[test]
    fn arabic_runs_from_the_right() {
        let d = laid("Kindle\n\nنص عن Kindle", 22.0);
        let lines: Vec<&Line> = d.lines.iter().filter(|l| !l.gap).collect();
        assert_eq!((lines[0].from_right, lines[1].from_right), (false, true));
    }

    #[test]
    fn odd_files_are_shown_too() {
        for text in ["", "\n\n", "---\na: b\n---\n", "| a |\n|---|\n", "- \n- [ ]\n", "```", "![x](../../secret.png)", "<div>\n</div>"] {
            let d = laid(text, 22.0);
            assert_eq!(d.starts.len(), 1, "{text:?}");
        }
        let tall = format!("| a | b |\n|---|---|\n| {} | y |\n| after | z |\n", "many words ".repeat(900));
        let d = laid(&tall, 22.0);
        assert!(d.starts.len() > 2 && d.lines.iter().any(|l| words(l) == "after"), "a huge cell is not cut off");
    }

    #[test]
    fn wide_columns_share_what_narrow_ones_leave() {
        assert_eq!(share(&[30, 40], 200), [30, 40]);
        assert_eq!(share(&[30, 400, 500], 230), [30, 100, 100]);
        assert_eq!(share(&[400; 3], 300), [100; 3]);
    }
}
