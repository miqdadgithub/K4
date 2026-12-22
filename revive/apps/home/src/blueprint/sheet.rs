//! A Markdown file laid out on drawing sheets: lines of text, boxes to tick, tables, code,
//! pictures and what its CSS asks for, all measured once so turning a sheet only has to draw it.
use ink_ui::text::pieces;
use ink_ui::{Canvas, Fonts, TextStyle, Weight};
use k4_platform::Rect;
use revive_core::covers::picture_size;
use std::borrow::Cow;
use std::path::{Path, PathBuf};

use super::css::{tracks, Align, Length, Sheet, Show, Step, Style};
use super::dom::{read, Node, SNIPPET};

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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Ink,
    Soft,
    Shade,
    /// From the file, as it is on white paper.
    Grey(u8),
}

impl Tone {
    /// On white paper.
    pub fn grey(self) -> u8 {
        PAPER.grey(self)
    }
}

impl Look {
    fn grey(&self, tone: Tone) -> u8 {
        match tone {
            Tone::Ink => self.ink,
            Tone::Soft => self.soft,
            Tone::Shade => self.shade,
            Tone::Grey(g) => (self.ink as i32 + (self.paper as i32 - self.ink as i32) * g as i32 / 255) as u8,
        }
    }
}

/// The box around some words of a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chip {
    back: Option<Tone>,
    border: [i32; 4],
    edge: Tone,
    radius: i32,
    /// Room above and below the letters.
    pad: (i32, i32),
}

/// How a run of letters looks. Italics are underlined, as on a typewriter: the fonts have none.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pen {
    weight: Weight,
    size: f32,
    tone: Tone,
    under: bool,
    struck: bool,
    up: i32,
    chip: Option<Chip>,
}

impl Pen {
    fn of(s: &Style) -> Pen {
        let weight = if s.code {
            Weight::Code
        } else if s.bold {
            Weight::Bold
        } else {
            Weight::Regular
        };
        Pen { weight, size: s.size.round(), tone: s.tone(), under: s.slant || s.under, struck: s.struck, up: s.up, chip: s.chip }
    }

    fn style(&self) -> TextStyle {
        TextStyle { weight: self.weight, size: self.size, grey: 0 }
    }
}

/// One thing on a line; places count from the text's left end and the line's top.
#[derive(Debug, PartialEq)]
pub enum Part {
    /// `y` is the baseline.
    Text { x: i32, y: i32, w: i32, text: String, weight: Weight, size: f32, tone: Tone, under: bool, struck: bool },
    /// A box to tick; `at` is where its `[ ]` stands in the file.
    Tick { r: Rect, done: bool, at: usize },
    Bar(Rect, Tone),
    /// It may reach over the lines after it. Borders: top, right, bottom, left.
    Frame { r: Rect, border: [i32; 4], edge: Tone, back: Option<Tone>, radius: i32 },
    Picture(Rect, PathBuf),
}

impl Part {
    fn shift(&mut self, by: (i32, i32)) {
        let (x, y) = match self {
            Part::Text { x, y, .. } => (x, y),
            Part::Tick { r, .. } | Part::Bar(r, _) | Part::Frame { r, .. } | Part::Picture(r, _) => (&mut r.x, &mut r.y),
        };
        *x += by.0;
        *y += by.1;
    }
}

#[derive(Debug, Default)]
pub struct Line {
    /// Its place in the file: about where its text starts, and more for each line.
    pub at: usize,
    pub h: i32,
    pub parts: Vec<Part>,
    /// Empty space, left out at the top of a sheet.
    gap: bool,
    /// Stays on one sheet with the line after it: 1 if possible, 2 always.
    keep: u8,
    /// Level and title of the headings on it.
    heads: Vec<(usize, String)>,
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
    /// The file has HTML or CSS that can be run.
    pub runs: bool,
}

impl Sheets {
    /// The lines of sheet `n`, without empty space at its end.
    pub fn lines_of(&self, n: usize) -> std::ops::Range<usize> {
        let (start, end) = (self.starts[n], self.starts.get(n + 1).copied().unwrap_or(self.lines.len()));
        start..(start..end).rev().find(|&i| !self.lines[i].gap).map_or(start, |i| i + 1)
    }

    /// The sheet that `line` is on.
    pub fn sheet_of(&self, line: usize) -> usize {
        self.starts.partition_point(|&s| s <= line).saturating_sub(1)
    }

    /// The sheet that shows place `at` of the file.
    pub fn sheet_at(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s == 0 || self.lines.get(s).is_some_and(|l| l.at <= at)).saturating_sub(1)
    }

    /// Every box to tick: its line, its place in the file, and whether it is ticked.
    pub fn ticks(&self) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
        self.lines.iter().enumerate().flat_map(|(i, l)| l.parts.iter().filter_map(move |p| if let Part::Tick { done, at, .. } = p { Some((i, *at, *done)) } else { None }))
    }
}

enum Span<'a> {
    Text(Pen, Cow<'a, str>),
    /// Empty room inside a chip.
    Pad(Pen, f32),
    Break,
}

enum Marker {
    Bullet,
    Number(String),
    Tick { done: bool, at: usize },
}

/// Where a block may stand.
#[derive(Clone, Copy)]
struct Area {
    x: i32,
    w: i32,
}

/// Room to measure how wide something would like to be.
const WIDE: i32 = 100_000;
/// Columns inside columns; deeper ones stand under each other.
const DEEP: usize = 3;

struct Press<'a> {
    f: &'a Fonts,
    folder: &'a Path,
    /// Of normal text.
    size: f32,
    /// Of a sheet.
    h: i32,
    css: &'a Sheet,
    snippet_css: &'a Sheet,
    /// The elements around what is being laid out, and itself.
    path: Vec<Step<'a>>,
    lines: Vec<Line>,
    /// Text not laid out yet, and the bullet or box in front of it.
    spans: Vec<Span<'a>>,
    marker: Option<Marker>,
    /// Where the text being laid out starts in the file, and how many of its letters are done.
    at: usize,
    laid: usize,
    /// The level of the heading being read, until its first line is laid out.
    head: Option<usize>,
    in_head: bool,
    in_snippet: bool,
    /// The right end of the widest thing.
    reach: i32,
    deep: usize,
}

/// `text`, a Markdown file in `folder`, on sheets of `w`×`h` with letters of `size`. `run`:
/// its CSS is used and its HTML snippets give their result; else their code is shown.
pub fn lay_out(text: &str, folder: &Path, f: &Fonts, size: f32, (w, h): (i32, i32), run: bool) -> Sheets {
    let doc = read(text, run);
    let (css, snippet_css) = (Sheet::parse(&doc.css), Sheet::parse(&doc.snippet_css));
    let root = Step { node: &doc.root, index: 0, count: 1 };
    let mut p = Press {
        f,
        folder,
        size,
        h,
        css: &css,
        snippet_css: &snippet_css,
        path: vec![root],
        lines: Vec::new(),
        spans: Vec::new(),
        marker: None,
        at: 0,
        laid: 0,
        head: None,
        in_head: false,
        in_snippet: false,
        reach: 0,
        deep: 0,
    };
    // The sheet is the body's box: only the look of its text counts.
    let s = Style { back: None, on: 255, ..css.style(&Style::root(size), &p.path, size) };
    let a = Area { x: 0, w };
    p.kids(&doc.root, &s, a);
    p.flush(&s, a, false);
    let mut out = Sheets { lines: p.lines, runs: doc.runs, ..Default::default() };
    let mut at = 0;
    for (line, l) in out.lines.iter_mut().enumerate() {
        at = at.max(l.at);
        l.at = at;
        out.heads.extend(l.heads.drain(..).map(|(level, title)| Head { level, title, line }));
    }
    out.starts = sheets(&out.lines, h);
    out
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
            let cut = |keep: u8| (start + 1..=i).rev().find(|&b| lines[b - 1].keep < keep);
            let Some(next) = first(cut(1).or_else(|| cut(2)).unwrap_or(i)) else { break };
            starts.push(next);
            (used, i) = (0, next);
        } else {
            i += 1;
        }
    }
    starts
}

/// Whether the text of `node` is Arabic, by its first letter.
fn is_arabic(node: &Node) -> Option<bool> {
    arabic(&node.text).or_else(|| node.kids.iter().find_map(is_arabic))
}

fn arabic(text: &str) -> Option<bool> {
    text.chars().find(|c| c.is_alphabetic()).map(|c| matches!(c, '\u{600}'..='\u{6ff}'))
}

type Each<'a, 'f> = &'f mut dyn FnMut(&mut Press<'a>, &'a Node, Style);

impl<'a> Press<'a> {
    /// The elements in `node` with their looks; `path` leads to each while `f` runs.
    fn each(&mut self, node: &'a Node, s: &Style, f: Each<'a, '_>) {
        let count = node.kids.iter().filter(|k| !k.tag.is_empty()).count();
        for (index, k) in node.kids.iter().filter(|k| !k.tag.is_empty()).enumerate() {
            self.enter(Step { node: k, index, count }, s, f);
        }
    }

    fn enter(&mut self, step: Step<'a>, s: &Style, f: Each<'a, '_>) {
        self.path.push(step);
        let style = self.css.style(s, &self.path, self.size);
        if style.show != Show::None {
            f(self, step.node, style);
        }
        self.path.pop();
    }

    /// Text and elements in `node`, one after the other.
    fn kids(&mut self, node: &'a Node, s: &Style, a: Area) {
        let count = node.kids.iter().filter(|k| !k.tag.is_empty()).count();
        let mut index = 0;
        for k in &node.kids {
            if k.tag.is_empty() {
                self.text(&k.text, k.at, s);
            } else {
                self.enter(Step { node: k, index, count }, s, &mut |p, k, style| p.element(k, style, s, a));
                index += 1;
            }
        }
    }

    fn text(&mut self, text: &'a str, at: usize, s: &Style) {
        if self.spans.is_empty() {
            (self.at, self.laid) = (at, 0);
        }
        let text = if s.upper { text.to_uppercase().into() } else { text.into() };
        self.spans.push(Span::Text(Pen::of(s), text));
    }

    fn element(&mut self, node: &'a Node, mut s: Style, around: &Style, a: Area) {
        match node.tag.as_ref() {
            "br" => return self.spans.push(Span::Break),
            "input" => {
                if let Some(done) = node.attr("tick") {
                    self.marker = Some(Marker::Tick { done: !done.is_empty(), at: node.at });
                } else if matches!(node.attr("type"), Some("checkbox" | "radio")) {
                    let back = node.attr("checked").map(|_| Tone::Ink);
                    let chip = Chip { back, border: [2; 4], edge: Tone::Ink, radius: 0, pad: (0, 0) };
                    self.spans.push(Span::Pad(Pen { chip: Some(chip), ..Pen::of(around) }, (s.size * 0.9).round()));
                }
                return;
            }
            "img" => {
                if let Some((file, size)) = self.picture_file(node) {
                    self.flush(around, a, false);
                    self.gap(s.margin[0]);
                    self.picture(file, size, node.at, &s, a);
                    self.gap(s.margin[2]);
                } else if let Some(alt) = node.attr("alt") {
                    self.text(alt, node.at, around);
                } else {
                    self.kids(node, around, a);
                }
                return;
            }
            _ => {}
        }
        if s.show != Show::Inline {
            // A list right after a bullet: the bullet has a line of its own.
            self.flush(around, a, matches!(node.tag.as_ref(), "ul" | "ol"));
            return self.block(node, s, a);
        }
        if s.back.is_some() || s.border != [0; 4] {
            s.chip = Some(Chip { back: s.back, border: s.border, edge: s.edge, radius: s.radius, pad: (s.pad[0], s.pad[2]) });
        }
        // Room at its ends, inside its chip.
        let pen = Pen::of(&s);
        let own = s.chip.is_some() && s.chip != around.chip;
        let pads = if own { (s.pad[3].max(2), s.pad[1].max(2)) } else { (0, 0) };
        let pad = |p: &mut Self, w: i32| if w > 0 { p.spans.push(Span::Pad(pen, w as f32)) };
        if own && self.spans.is_empty() {
            (self.at, self.laid) = (node.at, 0);
        }
        pad(self, pads.0);
        self.kids(node, &s, a);
        pad(self, pads.1);
    }

    /// Adds a line.
    fn push(&mut self, mut line: Line) {
        line.at = self.at + self.laid;
        self.laid += line.parts.iter().map(|p| if let Part::Text { text, .. } = p { text.chars().count() } else { 0 }).sum::<usize>();
        self.lines.push(line);
    }

    /// Empty space, unless there is as much already or nothing above it.
    fn gap(&mut self, h: i32) {
        match self.lines.last_mut() {
            None => {}
            Some(l) if l.gap => l.h = l.h.max(h),
            Some(l) => {
                let keep = l.keep;
                self.push(Line { h, gap: true, keep, ..Default::default() });
            }
        }
    }

    /// An element with a place of its own.
    fn block(&mut self, node: &'a Node, mut s: Style, a: Area) {
        let tag = node.tag.as_ref();
        s.chip = None;
        s.rtl = is_arabic(node).unwrap_or(s.rtl);
        if s.rtl && matches!(tag, "ul" | "ol" | "dd" | "blockquote") {
            s.pad.swap(1, 3);
            s.border.swap(1, 3);
        }
        self.gap(s.margin[0]);
        let room = a.w - s.margin[1] - s.margin[3];
        let limit = |l: Option<Length>| l.map_or(WIDE, |l| l.of(a.w as f32) as i32);
        let w = room.min(limit(s.width)).min(limit(s.max_width)).max(24);
        let x = a.x + s.margin[3] + match () {
            _ if s.center => (room - w) / 2,
            _ if s.rtl => room - w,
            _ => 0,
        };
        let (left, right) = (s.pad[3] + s.border[3], s.pad[1] + s.border[1]);
        let inner = Area { x: x + left, w: (w - left - right).max(16) };
        let before = std::mem::take(&mut self.reach);
        if s.back.is_some() || s.border != [0; 4] || s.pad[0] + s.pad[2] + s.height > 0 {
            let outer = std::mem::take(&mut self.lines);
            self.content(node, &s, inner);
            let lines = std::mem::replace(&mut self.lines, outer);
            self.frame(lines, &s, Area { x, w });
        } else {
            self.content(node, &s, inner);
        }
        let fixed = matches!(s.width, Some(Length::Dots(_)));
        self.reach = before.max(if fixed { x + w } else { self.reach + right } + s.margin[1]);
        self.gap(s.margin[2]);
    }

    fn content(&mut self, node: &'a Node, s: &Style, a: Area) {
        let tag = node.tag.as_ref();
        match tag {
            "table" if self.deep < DEEP => return self.table(node, s, a),
            "pre" => return self.code(node, s, a),
            "hr" => {
                if s.own_border {
                    (self.at, self.laid) = (node.at, 0);
                    self.push(Line { h: 2, parts: vec![Part::Bar(Rect { x: a.x, y: 0, w: a.w, h: 2 }, Tone::Soft)], ..Default::default() });
                }
                return;
            }
            SNIPPET => {
                // A page of its own.
                let css = std::mem::replace(&mut self.css, self.snippet_css);
                let path = std::mem::take(&mut self.path);
                let outside = std::mem::replace(&mut self.in_snippet, true);
                self.each(node, &Style { on: s.on, ..Style::root(self.size) }, &mut |p, k, style| p.block(k, style, a));
                (self.css, self.path, self.in_snippet) = (css, path, outside);
                return;
            }
            "li" if !s.bare => {
                let list = self.path.len().checked_sub(2).map(|i| self.path[i].node).filter(|l| l.tag == "ol");
                let index = self.path.last().map_or(0, |p| p.index);
                self.marker = Some(match list {
                    Some(l) => Marker::Number(format!("{}.", l.attr("start").and_then(|n| n.parse().ok()).unwrap_or(1usize).saturating_add(index))),
                    None => Marker::Bullet,
                });
                (self.at, self.laid) = (node.at, 0);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = (tag.as_bytes()[1] - b'0') as usize;
                self.head = (!self.in_snippet).then_some(level);
                self.in_head = true;
                self.kids(node, s, a);
                self.flush(s, a, false);
                if s.own_border {
                    let rule = |y, h| Part::Bar(Rect { x: a.x, y, w: a.w, h }, Tone::Ink);
                    let parts = if level == 1 { vec![rule(6, 3), rule(11, 1)] } else { vec![rule(5, 1)] };
                    self.push(Line { h: if level == 1 { 12 } else { 6 }, parts, keep: 1, ..Default::default() });
                }
                (self.head, self.in_head) = (None, false);
                return;
            }
            _ => {}
        }
        if matches!(s.show, Show::Flex | Show::Grid) && self.deep < DEEP {
            // Loose text among the columns: laid out as text.
            if node.kids.iter().all(|k| !k.tag.is_empty() || k.text.trim().is_empty()) {
                return self.columns(node, s, a);
            }
        }
        self.kids(node, s, a);
        self.flush(s, a, tag == "li");
        if tag == "li" {
            self.marker = None;
        }
    }

    /// Lays out the text read so far. `force`: also when there is only a bullet.
    fn flush(&mut self, s: &Style, mut a: Area, force: bool) {
        let mut spans = std::mem::take(&mut self.spans);
        let blank = |s: &Span| match s {
            Span::Text(_, t) => t.trim().is_empty(),
            Span::Pad(..) => false,
            Span::Break => true,
        };
        if spans.iter().all(blank) {
            if !(force && self.marker.is_some()) {
                return;
            }
            spans.clear();
        }
        let rtl = spans.iter().find_map(|s| if let Span::Text(_, t) = s { arabic(t) } else { None }).unwrap_or(s.rtl);
        let marker = self.marker.take();
        if let Some(Marker::Tick { .. }) = marker {
            // Lists without room for bullets still have their boxes.
            let more = ((s.size * 1.5) as i32 - a.x).max(0);
            a = Area { x: a.x + more, w: a.w - more };
        }
        let mut heads = Vec::new();
        if let Some(level) = self.head.take() {
            let title: String = spans.iter().map(|s| match s {
                Span::Text(_, t) => t,
                _ => " ",
            }).collect();
            heads.push((level, title.trim().to_string()));
        }
        for (i, runs) in self.flow(&spans, a.w, rtl).into_iter().enumerate() {
            let size = runs.iter().map(|r| r.pen.size).fold(if runs.is_empty() { s.size } else { 0.0 }, f32::max);
            let mut h = (size * s.leading).round() as i32;
            let mut y = (h as f32 / 2.0 + size * 0.36).round() as i32;
            let chip_top = |p: Pen, c: Chip| (p.size * 0.86) as i32 + c.pad.0 + c.border[0];
            let chip_end = |p: Pen, c: Chip| (p.size * 0.26) as i32 + c.pad.1 + c.border[2];
            for (p, c) in runs.iter().filter_map(|r| Some((r.pen, r.pen.chip?))) {
                let more = (chip_top(p, c) + 2 - y).max(0);
                y += more;
                h = (h + more).max(y + chip_end(p, c) + 2);
            }
            let width = line_width(&runs);
            self.reach = self.reach.max(a.x + width);
            let left = a.x + match s.align {
                Align::Middle => (a.w - width).max(0) / 2,
                Align::End => (a.w - width).max(0),
                _ if rtl => (a.w - width).max(0),
                _ => 0,
            };
            let mut parts = Vec::with_capacity(runs.len());
            for r in runs {
                let pen = r.pen;
                let x = left as f32 + if rtl { width as f32 - r.x - r.w } else { r.x };
                if let Some(c) = pen.chip {
                    let top = y - chip_top(pen, c);
                    let r = Rect { x: x.round() as i32, y: top, w: r.w.round() as i32, h: y + chip_end(pen, c) - top };
                    parts.push(Part::Frame { r, border: c.border, edge: c.edge, back: c.back, radius: c.radius });
                }
                if !r.text.is_empty() {
                    let x = x + if rtl { r.w - r.lead - r.text_w } else { r.lead };
                    let Pen { weight, size, tone, under, struck, up, .. } = pen;
                    parts.push(Part::Text { x: x.round() as i32, y: y - up, w: r.text_w.round() as i32, text: r.text, weight, size, tone, under, struck });
                }
            }
            if i == 0 {
                parts.extend(marker.as_ref().map(|m| self.mark(m, a, (y, h), s, rtl)));
            }
            self.push(Line { h, parts, keep: self.in_head as u8, heads: std::mem::take(&mut heads), ..Default::default() });
        }
    }

    /// The bullet, number or box in front of the text in `a`.
    fn mark(&self, marker: &Marker, a: Area, (y, h): (i32, i32), s: &Style, rtl: bool) -> Part {
        let size = s.size;
        let em = |n: f32| (n * size) as i32;
        let place = |before: i32, w: i32| if rtl { a.x + a.w + before - w } else { (a.x - before).max(0) };
        match marker {
            Marker::Bullet => {
                let b = em(0.28);
                Part::Bar(Rect { x: place(em(0.8), b), y: (h - b) / 2, w: b, h: b }, s.tone())
            }
            Marker::Number(n) => {
                let w = self.f.measure(&TextStyle { weight: Weight::Bold, size, grey: 0 }, n);
                Part::Text { x: place(w + em(0.35), w), y, w, text: n.clone(), weight: Weight::Bold, size, tone: s.tone(), under: false, struck: false }
            }
            Marker::Tick { done, at } => {
                let b = em(0.9);
                Part::Tick { r: Rect { x: place(em(1.25), b), y: (h - b) / 2, w: b, h: b }, done: *done, at: *at }
            }
        }
    }

    /// `spans` broken into lines at most `w` wide.
    fn flow(&self, spans: &[Span], w: i32, rtl: bool) -> Vec<Vec<Run>> {
        let mut flow = Flow { f: self.f, w: w as f32, rtl, lines: vec![Vec::new()], pen: 0.0, word: Vec::new(), space: false };
        for span in spans {
            let (pen, text) = match span {
                Span::Text(pen, text) => (*pen, text),
                Span::Pad(pen, w) => {
                    flow.word.push((*pen, "", *w));
                    continue;
                }
                Span::Break => {
                    flow.place();
                    flow.new_line();
                    continue;
                }
            };
            for p in pieces(text) {
                if p.breaks {
                    let empty = flow.word.is_empty();
                    flow.place();
                    flow.space = p.space || (empty && flow.space);
                }
                if !p.text.is_empty() {
                    flow.word.push((pen, p.text, self.f.width(&pen.style(), p.text)));
                }
            }
        }
        flow.place();
        flow.lines
    }

    fn code(&mut self, node: &'a Node, s: &Style, a: Area) {
        let mut code = String::new();
        node.all_text(&mut code);
        (self.at, self.laid) = (node.at, 0);
        let code = code.trim_start_matches('\n').trim_end().replace('\t', "    ");
        let room = a.w as f32;
        let width = |size: f32, l: &str| self.f.width(&TextStyle { weight: Weight::Code, size, grey: 0 }, l);
        let full = s.size.round();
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
        self.reach = self.reach.max(a.x + widest.min(room).ceil() as i32);
        for text in lines {
            let mut parts = Vec::new();
            if !text.trim().is_empty() {
                parts.push(Part::Text { x: a.x, y, w: 0, text, weight: Weight::Code, size, tone: s.tone(), under: false, struck: false });
            }
            self.push(Line { h, parts, ..Default::default() });
        }
    }

    /// Adds `lines` with their background, border and room around them in `a`.
    fn frame(&mut self, mut lines: Vec<Line>, s: &Style, a: Area) {
        lines.pop_if(|l| l.gap);
        let at = lines.first().map_or(self.at + self.laid, |l| l.at);
        let end = lines.last().map_or(at, |l| l.at);
        let used = lines.iter().map(|l| l.h).sum::<i32>();
        let (top, mut bottom) = (s.pad[0] + s.border[0], s.pad[2] + s.border[2]);
        bottom += (s.height - used - top - bottom).clamp(0, self.h / 2);
        let h = top + used + bottom;
        let (border, edge, back) = (s.border, s.edge, s.back);
        let sides = border.iter().filter(|b| **b > 0).count();
        if h <= self.h && (back.is_some() || sides > 1) {
            let frame = Part::Frame { r: Rect { x: a.x, y: 0, w: a.w, h }, border, edge, back, radius: s.radius };
            self.lines.push(Line { at, h: top, parts: vec![frame], keep: 2, ..Default::default() });
            self.lines.extend(lines.into_iter().map(|l| Line { keep: 2, ..l }));
            self.lines.push(Line { at: end, h: bottom, ..Default::default() });
            return;
        }
        // Over several sheets: every line has its piece of the frame.
        let piece = |h: i32, top: i32, bottom: i32| Part::Frame { r: Rect { x: a.x, y: 0, w: a.w, h }, border: [top, border[1], bottom, border[3]], edge, back, radius: 0 };
        if top > 0 {
            self.lines.push(Line { at, h: top, parts: vec![piece(top, border[0], 0)], keep: 1, ..Default::default() });
        }
        for mut l in lines {
            l.parts.insert(0, piece(l.h, 0, 0));
            self.lines.push(l);
        }
        if bottom > 0 {
            self.lines.push(Line { at: end, h: bottom, parts: vec![piece(bottom, 0, border[2])], ..Default::default() });
        }
    }

    /// `node` laid out by itself, `w` wide: its lines and its right end.
    fn alone(&mut self, node: &'a Node, s: Style, w: i32) -> (Vec<Line>, i32) {
        let outer = (std::mem::take(&mut self.lines), std::mem::take(&mut self.spans), self.marker.take(), std::mem::take(&mut self.reach));
        self.deep += 1;
        self.block(node, s, Area { x: 0, w });
        self.deep -= 1;
        self.lines.pop_if(|l| l.gap);
        let done = (std::mem::take(&mut self.lines), self.reach + 1);
        (self.lines, self.spans, self.marker, self.reach) = outer;
        done
    }

    /// Columns beside each other as one line, each with its left end.
    fn join(&mut self, columns: Vec<(i32, Vec<Line>)>, level: bool, overlap: i32) {
        let tall = |lines: &[Line]| lines.iter().map(|l| l.h).sum::<i32>();
        let h = columns.iter().map(|c| tall(&c.1)).max().unwrap_or(0);
        if h > self.h {
            // Too tall for a sheet: one under the other.
            self.lines.extend(columns.into_iter().flat_map(|c| c.1));
            return;
        }
        let mut all = Line { h: h - overlap, at: columns.iter().filter_map(|c| c.1.first()).map(|l| l.at).min().unwrap_or(self.at), ..Default::default() };
        for (x, mut lines) in columns {
            let own = tall(&lines);
            let mut y = if level { (h - own) / 2 } else { 0 };
            // The box of a column is as tall as its neighbours.
            if let (false, Some(Part::Frame { r, .. })) = (level, lines.first_mut().and_then(|l| l.parts.first_mut())) {
                if r.h == own {
                    r.h = h;
                }
            }
            for mut l in lines {
                l.parts.iter_mut().for_each(|p| p.shift((x, y)));
                all.parts.append(&mut l.parts);
                all.heads.append(&mut l.heads);
                y += l.h;
            }
        }
        self.lines.push(all);
    }

    /// The rows of a table, wherever they are in it.
    fn rows(&mut self, node: &'a Node, s: &Style, f: Each<'a, '_>) {
        self.each(node, s, &mut |p, k, style| match k.tag.as_ref() {
            "tr" => f(p, k, style),
            "thead" | "tbody" | "tfoot" => p.rows(k, &style, f),
            _ => {}
        });
    }

    fn table(&mut self, node: &'a Node, s: &Style, a: Area) {
        self.each(node, s, &mut |p, k, style| {
            if k.tag == "caption" {
                p.block(k, style, a);
            }
        });
        let span = |cell: &Node| cell.attr("colspan").and_then(|n| n.parse().ok()).unwrap_or(1usize).clamp(1, 40);
        let mut natural: Vec<i32> = Vec::new();
        self.rows(node, s, &mut |p, tr, row| {
            let mut c = 0;
            p.each(tr, &row, &mut |p, cell, style| {
                let n = span(cell);
                natural.resize(natural.len().max(c + n), 0);
                if n == 1 {
                    let (_, w) = p.alone(cell, Style { width: None, ..style }, WIDE);
                    natural[c] = natural[c].max(w);
                }
                c += n;
            });
        });
        // Borders of neighbours lie on each other.
        let mut widths = share(&natural, a.w + natural.len() as i32 - 1);
        let total = |widths: &[i32]| widths.iter().map(|w| w - 1).sum::<i32>() + 1;
        let wanted = s.width.map_or(0, |w| w.of(a.w as f32) as i32).min(a.w);
        let (more, n) = ((wanted - total(&widths)).max(0), widths.len() as i32);
        for (i, w) in widths.iter_mut().enumerate() {
            *w += more * (i as i32 + 1) / n - more * i as i32 / n;
        }
        let total = total(&widths);
        self.reach = self.reach.max(a.x + total);
        self.rows(node, s, &mut |p, tr, row| {
            let (mut c, mut x, mut cells) = (0, 0, Vec::new());
            let head = tr.kids.iter().any(|k| k.tag == "th");
            p.each(tr, &row, &mut |p, cell, mut style| {
                let n = span(cell);
                let w = widths[c..c + n].iter().map(|w| w - 1).sum::<i32>() + 1;
                if style.back.is_none() {
                    (style.back, style.on) = (row.back, row.on);
                }
                let (lines, _) = p.alone(cell, Style { width: None, ..style }, w);
                cells.push((a.x + if s.rtl { a.w - x - w } else { x }, lines));
                x += w - 1;
                c += n;
            });
            let before = p.lines.len();
            p.join(cells, false, 1);
            if let (true, Some(l)) = (head && p.lines.len() == before + 1, p.lines.last_mut()) {
                l.keep = 1;
            }
        });
        // The border at the bottom of the last row.
        if let Some(l) = self.lines.last_mut() {
            l.h += 1;
        }
    }

    /// `display: flex` and `display: grid`.
    fn columns(&mut self, node: &'a Node, s: &Style, a: Area) {
        // Each element's width as it would like it, its share of free room, and how many tracks it covers.
        let mut items: Vec<(i32, f32, usize)> = Vec::new();
        let grid = s.show == Show::Grid;
        if s.down && !grid {
            let mut first = true;
            return self.each(node, s, &mut |p, k, style| {
                if !std::mem::take(&mut first) {
                    p.gap(s.gap);
                }
                p.block(k, Style { show: style.show.boxed(), ..style }, a);
            });
        }
        self.each(node, s, &mut |p, k, style| {
            let of = |l: Length| l.of(a.w as f32) as i32 + style.margin[1] + style.margin[3];
            let (grow, cells) = (style.grow, style.span);
            let base = if grid {
                0
            } else {
                let least = style.min_width.map_or(0, of);
                let most = style.max_width.map_or(WIDE, of);
                match style.basis.or(style.width) {
                    Some(l) => of(l),
                    None => p.alone(k, Style { show: style.show.boxed(), ..style }, WIDE).1,
                }
                .min(most)
                .max(least)
            };
            items.push((base, grow, cells));
        });
        // The place of each: its row, left end and width.
        let mut places: Vec<(usize, i32, i32)> = Vec::new();
        if grid {
            let tracks = tracks(s.columns.as_deref().unwrap_or("1fr"), a.w, s.gap, self.size);
            let (mut row, mut c) = (0, 0);
            for (_, _, n) in items {
                let n = n.clamp(1, tracks.len());
                if c + n > tracks.len() {
                    (row, c) = (row + 1, 0);
                }
                let left = tracks[..c].iter().map(|w| w + s.gap).sum::<i32>();
                places.push((row, left, tracks[c..c + n].iter().map(|w| w + s.gap).sum::<i32>() - s.gap));
                c += n;
            }
        } else {
            let mut from = 0;
            let mut row = 0;
            while from < items.len() {
                let mut used = items[from].0;
                let mut to = from + 1;
                while to < items.len() && (!s.wrap || used + s.gap + items[to].0 <= a.w) {
                    used += s.gap + items[to].0;
                    to += 1;
                }
                let gaps = s.gap * (to - from - 1) as i32;
                let mut widths: Vec<i32> = items[from..to].iter().map(|i| i.0).collect();
                let free = a.w - used;
                let grow: f32 = items[from..to].iter().map(|i| i.1).sum();
                let (mut x, mut between) = (0, s.gap);
                if free < 0 {
                    widths = share(&widths, a.w - gaps);
                } else if grow > 0.0 {
                    for (w, i) in widths.iter_mut().zip(&items[from..to]) {
                        *w += (free as f32 * i.1 / grow) as i32;
                    }
                } else {
                    match s.spread {
                        Align::Middle => x = free / 2,
                        Align::End => x = free,
                        Align::Between if widths.len() > 1 => between += free / (widths.len() as i32 - 1),
                        _ => {}
                    }
                }
                for w in widths {
                    places.push((row, x, w));
                    x += w + between;
                }
                (from, row) = (to, row + 1);
            }
        }
        self.reach = self.reach.max(a.x + places.iter().map(|p| p.1 + p.2).max().unwrap_or(0));
        let (mut i, mut row, mut cells) = (0, 0, Vec::new());
        self.each(node, s, &mut |p, k, style| {
            let (at, x, w) = places[i];
            i += 1;
            if at != row {
                row = at;
                p.join(std::mem::take(&mut cells), s.level, 0);
                p.gap(s.gap);
            }
            let style = Style { show: style.show.boxed(), width: if grid { style.width } else { None }, max_width: None, ..style };
            let (lines, _) = p.alone(k, style, w);
            cells.push((a.x + if s.rtl { a.w - x - w } else { x }, lines));
        });
        if !cells.is_empty() {
            self.join(cells, s.level, 0);
        }
    }

    /// The picture of an `img` and its size, if it is beside the text or in a folder there.
    fn picture_file(&self, node: &Node) -> Option<(PathBuf, (u32, u32))> {
        let url = node.attr("src")?;
        if url.contains("..") || url.starts_with('/') {
            return None;
        }
        let file = self.folder.join(url.replace("%20", " "));
        let size = picture_size(&file)?;
        Some((file, size))
    }

    fn picture(&mut self, file: PathBuf, (w, h): (u32, u32), at: usize, s: &Style, a: Area) {
        (self.at, self.laid) = (at, 0);
        let limit = |l: Option<Length>| l.map_or(f32::MAX, |l| l.of(a.w as f32));
        let wanted = limit(s.width).min(limit(s.max_width)).min(a.w as f32).max(8.0);
        let scale = (wanted / w as f32).min(self.h as f32 / h as f32).min(1.0);
        let (w, h) = (((w as f32 * scale) as i32).max(1), ((h as f32 * scale) as i32).max(1));
        self.reach = self.reach.max(a.x + w);
        let x = a.x + if a.w == WIDE { 0 } else { (a.w - w) / 2 };
        self.push(Line { h, parts: vec![Part::Picture(Rect { x, y: 0, w, h }, file)], ..Default::default() });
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
    /// Where its text starts in it, and how wide that is.
    lead: f32,
    text_w: f32,
    pen: Pen,
    text: String,
}

fn line_width(line: &[Run]) -> i32 {
    line.last().map_or(0, |r| (r.x + r.w).ceil() as i32)
}

/// Puts words on lines.
struct Flow<'a> {
    f: &'a Fonts,
    w: f32,
    rtl: bool,
    lines: Vec<Vec<Run>>,
    pen: f32,
    /// The word being read; its parts may look different (`**bold**ly`), empty ones are room in a chip.
    word: Vec<(Pen, &'a str, f32)>,
    /// A space stands before it.
    space: bool,
}

impl Flow<'_> {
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
        let mut gap = if self.space && self.pen > 0.0 { self.f.width(&pen.style(), " ") } else { 0.0 };
        if self.pen > 0.0 && self.pen + gap + w > self.w {
            self.new_line();
            gap = 0.0;
        }
        if w > self.w {
            // Longer than a line (an address): broken anywhere.
            let letters = word.iter().flat_map(|&(pen, t, _)| t.char_indices().map(move |(i, c)| (pen, &t[i..i + c.len_utf8()])));
            word = letters.map(|(pen, t)| (pen, t, self.f.width(&pen.style(), t))).collect();
        }
        for &(pen, text, w) in &word {
            if self.pen > 0.0 && self.pen + gap + w > self.w {
                self.new_line();
                gap = 0.0;
            }
            let x = self.pen + gap;
            let line = self.lines.last_mut().expect("never empty");
            if line.last().is_none_or(|r| r.pen != pen) {
                line.push(Run { x, w: 0.0, lead: 0.0, text_w: 0.0, pen, text: String::new() });
                gap = 0.0;
            }
            let run = line.last_mut().expect("just added");
            run.w = x + w - run.x;
            if !text.is_empty() {
                if run.text.is_empty() {
                    run.lead = x - run.x;
                    if self.rtl {
                        // Says which way a line runs that starts with the other script.
                        run.text.push('\u{200f}');
                    }
                } else if gap > 0.0 {
                    run.text.push(' ');
                }
                run.text.push_str(text);
                run.text_w = run.w - run.lead;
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

/// Draws `line` with the left end of its text and its top at `at`. `chosen`: the place in the
/// file of the box the cursor is on. Pictures are the caller's.
pub fn draw_line(c: &mut Canvas, f: &Fonts, line: &Line, at: (i32, i32), look: &Look, chosen: Option<usize>, dark: u8) {
    let place = |r: Rect| Rect { x: at.0 + r.x, y: at.1 + r.y, ..r };
    for part in &line.parts {
        match part {
            Part::Text { x, y, w, text, weight, size, tone, under, struck } => {
                let grey = look.grey(*tone);
                f.draw(c, &TextStyle { weight: *weight, size: *size, grey }, at.0 + x, at.1 + y, text, dark);
                for (on, up) in [(*under, -3), (*struck, (*size * 0.3) as i32)] {
                    if on {
                        c.fill_rect(Rect { x: at.0 + x, y: at.1 + y - up, w: *w, h: 1 }, grey);
                    }
                }
            }
            Part::Bar(r, tone) => c.fill_rect(place(*r), look.grey(*tone)),
            Part::Frame { r, border, edge, back, radius } => {
                let (r, edge) = (place(*r), look.grey(*edge));
                let [top, right, bottom, left] = *border;
                if *radius > 0 && border.iter().all(|b| *b == top) {
                    c.rounded_rect(r, *radius, back.map(|b| look.grey(b)), (top > 0).then_some((top, edge)));
                    continue;
                }
                if let Some(b) = back {
                    c.fill_rect(r, look.grey(*b));
                }
                c.fill_rect(Rect { h: top, ..r }, edge);
                c.fill_rect(Rect { y: r.y + r.h - bottom, h: bottom, ..r }, edge);
                c.fill_rect(Rect { w: left, ..r }, edge);
                c.fill_rect(Rect { x: r.x + r.w - right, w: right, ..r }, edge);
            }
            Part::Tick { r, done, at } => {
                let r = place(*r);
                if chosen == Some(*at) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_ui::Family;

    const HARD: &str = "# Hard *things* and `code`\n\nText with **bold**, ~~struck~~ and https://example.com/a/very/long/path/that/does/not/fit/on/one/line/at/all/because/it/never/ends.\n\n\
        - First\n  - Nested one that is long enough to need a second line of its own here\n    1. Deep\n- [ ] A box\n  - [x] A box inside\n\n> A quote\n>\n> - and a list\n\n\
        | Step | What to do before the next one can start |\n|---|---|\n| Glue | Press both parts together for a minute, then leave them alone until the glue is dry |\n\n\
        ```\na line of code that is much too long to fit on a single line of the sheet, so that it has to be broken somewhere, it does not matter where\n```\n\n\
        هذا نص **مهم** عن بيت الطيور في الحديقة، وفيه كلمة Kindle في وسطه ورقم 2026 أيضا.\n\n---\n\nEnd.\n";

    const CARDS: &str = "<style>\n:root { --line: #999 }\n.row { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px }\n.card { border: 2px solid var(--line); border-radius: 8px; padding: 10px; background: #eee }\n\
        .bar { display: flex; justify-content: space-between }\n.badge { background: #111; color: #fff; padding: 2px 8px; border-radius: 9px }\n</style>\n\n\
        <div class=\"row\">\n<div class=\"card\"><h3>One</h3><p>Short</p></div>\n<div class=\"card\"><h3>Two</h3><p>Text that needs a few more lines than its neighbour</p></div>\n<div class=\"card\">Three <span class=\"badge\">new</span></div>\n<div class=\"card\">Four</div>\n</div>\n\n\
        <div class=\"bar\"><span>left</span><b>right</b></div>\n\n";

    fn laid(text: &str, size: f32) -> Sheets {
        lay_out(text, Path::new("/"), &Fonts::embedded(), size, (524, 690), true)
    }

    fn place(p: &Part) -> Rect {
        match p {
            Part::Text { x, y, w, .. } => Rect { x: *x, y: *y, w: *w, h: 0 },
            Part::Bar(r, _) | Part::Picture(r, _) | Part::Tick { r, .. } | Part::Frame { r, .. } => *r,
        }
    }

    /// Where the text `t` starts, in the first line that has it.
    fn find(d: &Sheets, t: &str) -> Rect {
        d.lines.iter().flat_map(|l| &l.parts).find(|p| matches!(p, Part::Text { text, .. } if text == t)).map(place).unwrap_or_else(|| panic!("no {t}"))
    }

    fn frames(d: &Sheets) -> Vec<Rect> {
        d.lines.iter().flat_map(|l| &l.parts).filter(|p| matches!(p, Part::Frame { .. })).map(place).collect()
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
                let text = format!("{}{CARDS}", HARD.repeat(6)).repeat(2);
                let d = lay_out(&text, Path::new("/"), &f, size, (524, 690), true);
                for n in 0..d.starts.len() {
                    let lines = &d.lines[d.lines_of(n)];
                    let used: i32 = lines.iter().map(|l| l.h).sum();
                    assert!(used <= 690, "{family:?} {size}: sheet {n} is {used} high");
                }
                for p in d.lines.iter().flat_map(|l| &l.parts) {
                    let r = place(p);
                    assert!(r.x >= 0 && r.x + r.w <= 525, "{family:?} {size}: {p:?}");
                }
                // A frame ends on the sheet it starts on.
                for n in 0..d.starts.len() {
                    let mut y = 0;
                    for l in &d.lines[d.lines_of(n)] {
                        for p in &l.parts {
                            assert!(y + place(p).y + place(p).h <= 691, "{family:?} {size}: {p:?} on sheet {n}");
                        }
                        y += l.h;
                    }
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
            assert_eq!(d.lines[s - 1].keep, 0, "cut after {:?}", words(&d.lines[s - 1]));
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
        assert_eq!(d.ticks().map(|t| t.2).collect::<Vec<_>>(), [false, true, true]);
    }

    #[test]
    fn looks_change_inside_a_word_without_a_space() {
        let d = laid("**bold**ly `x` done", 22.0);
        let Part::Text { x: a, w, .. } = &d.lines[0].parts[0] else { panic!() };
        let Part::Text { x: b, text, .. } = &d.lines[0].parts[1] else { panic!() };
        assert!((a + w - b).abs() <= 1, "no gap between them");
        assert_eq!(text, "ly");
        assert_eq!(d.lines[0].parts.len(), 4);
    }

    #[test]
    fn arabic_runs_from_the_right() {
        let d = laid("Kindle\n\n- نص عن Kindle", 22.0);
        let lines: Vec<&Line> = d.lines.iter().filter(|l| !l.gap).collect();
        assert_eq!(place(&lines[0].parts[0]).x, 0);
        let (text, bullet) = (place(&lines[1].parts[0]), place(&lines[1].parts[1]));
        assert_eq!(text.x + text.w, 524 - 33);
        assert!(bullet.x > text.x + text.w);
    }

    #[test]
    fn odd_files_are_shown_too() {
        for text in ["", "\n\n", "---\na: b\n---\n", "| a |\n|---|\n", "- \n- [ ]\n", "```", "![x](../../secret.png)", "<div>\n</div>"] {
            let d = laid(text, 22.0);
            assert_eq!(d.starts.len(), 1, "{text:?}");
        }
        let tall = format!("| a | b |\n|---|---|\n| {} | y |\n| after | z |\n", "many words ".repeat(900));
        let d = laid(&tall, 22.0);
        assert!(d.starts.len() > 2 && d.lines.iter().any(|l| words(l) == "afterz"), "a huge cell is not cut off");
    }

    #[test]
    fn css_boxes_stand_in_columns_and_are_equally_tall() {
        let d = laid(CARDS, 22.0);
        let f = frames(&d);
        assert_eq!((f[0].x, f[1].x, f[0].y, f[1].y), (0, 178, 0, 0));
        assert!(f[0].w == f[1].w && f[0].h == f[1].h && f[0].h > 100, "{f:?}");
        assert_eq!(find(&d, "One").x, 12, "border and padding");
        let end = find(&d, "right");
        assert!((520..=524).contains(&(end.x + end.w)), "{end:?}");
        assert_eq!(find(&d, "left").x, 0);
    }

    #[test]
    fn a_box_moves_to_the_next_sheet_whole_or_is_cut_with_its_sides() {
        let text = |n: usize| format!("{}<div style=\"border:2px solid\">\n\n{}</div>\n", "Text\n\n".repeat(11), "Inside\n\n".repeat(n));
        let d = laid(&text(9), 22.0);
        assert_eq!(d.starts.len(), 2);
        assert_eq!(frames(&d).len(), 1);
        assert!(matches!(d.lines[d.starts[1]].parts[0], Part::Frame { .. }));
        let d = laid(&text(30), 22.0);
        assert!(d.starts.len() > 2 && frames(&d).len() > 30, "a piece for each line");
    }

    #[test]
    fn flex_wraps_and_grows() {
        let row = |css: &str, item: &str| laid(&format!("<div style=\"display:flex;gap:10px;{css}\"><div style=\"{item}\">a</div><div style=\"{item}\">b</div><div style=\"{item}\">c</div></div>"), 22.0);
        assert_eq!(find(&row("", "flex:1"), "b").x, 178);
        assert_eq!(find(&row("", "width:100px"), "c").x, 220);
        let d = row("flex-wrap:wrap", "flex:1 1 200px");
        assert_eq!((find(&d, "b").x, find(&d, "c").x), (267, 0));
        let d = row("flex-direction:column", "");
        assert_eq!((find(&d, "b").x, d.lines.iter().filter(|l| !l.gap).count()), (0, 3));
        assert!(find(&row("justify-content:center", ""), "a").x > 200);
    }

    #[test]
    fn a_snippet_shows_its_result_and_its_boxes_can_be_ticked() {
        let text = "- [ ] <b>one</b>\n\n```html\n<h2>Inside</h2><p class=\"x\">Hello</p>\n```\n\n```css\n.x { text-align: right }\n```\n\n<div style=\"display:flex\">\n\n- [x] two\n\n- [ ] three\n\n</div>\n";
        let d = laid(text, 22.0);
        assert!(d.runs && d.heads.is_empty(), "headings of a snippet are not the file's");
        let hello = find(&d, "Hello");
        assert!((hello.x + hello.w - (524 - 13)).abs() <= 1);
        let ticks: Vec<&str> = d.ticks().map(|(_, at, _)| &text[at..at + 3]).collect();
        assert_eq!(ticks, ["[ ]", "[x]", "[ ]"]);
        let code = lay_out(text, Path::new("/"), &Fonts::embedded(), 22.0, (524, 690), false);
        assert!(code.lines.iter().any(|l| words(l).starts_with("<h2>Inside")));
    }

    #[test]
    fn deep_and_broken_html_is_shown_too() {
        let deep = |open: &str| format!("{}x\n", open.repeat(3000));
        let nested = format!("<div style=\"display:flex\">{}</div>", "<div style=\"display:flex;width:50%\"><b>".repeat(40));
        let wide = format!("<table><tr>{}</tr></table>", "<td>x</td>".repeat(200));
        for text in [deep("<div style='padding:9px;border:1px solid'>"), deep("> "), deep("<b>"), deep("<table><tr><td>"), nested, wide, "<table></table>".into(), "<td colspan=9999>x</td>".into(), "<table><tr></tr><tr><td colspan=0>a</table>".into(), "<div style='display:grid'></div>".into(), "<img>".into(), "<ul><ul><li></ul>".into(), "<div style='width:0;padding:999px;margin:999px;gap:999px;height:99999px'>x</div>".into()] {
            let d = laid(&text, 22.0);
            assert!(!d.starts.is_empty());
        }
    }

    #[test]
    fn wide_columns_share_what_narrow_ones_leave() {
        assert_eq!(share(&[30, 40], 200), [30, 40]);
        assert_eq!(share(&[30, 400, 500], 230), [30, 100, 100]);
        assert_eq!(share(&[400; 3], 300), [100; 3]);
    }
}
