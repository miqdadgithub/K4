//! The part of CSS that makes sense on a page of grey paper: selectors, variables, colours
//! (as greys), boxes, text, and rows and columns (`flex`, `grid`). What is not here is left out, as a
//! browser does with CSS it does not know.
use std::collections::HashMap;
use std::rc::Rc;

use super::dom::{Node, SNIPPET};
use super::sheet::{Chip, Tone};

/// Screen dots a page pretends to be wide.
const PAGE_W: f32 = 600.0;

/// An element on the way from the root, its place among its parent's elements, and their number.
#[derive(Clone, Copy)]
pub struct Step<'a> {
    pub node: &'a Node,
    pub index: usize,
    pub count: usize,
}

#[derive(Debug, Default, PartialEq)]
struct Simple {
    tag: String,
    id: String,
    classes: Vec<String>,
    /// `:nth-child(an+b)`; `:last-child` is `(0, 0)`.
    nth: Option<(usize, usize)>,
    /// A `>` stands between it and the one before.
    child: bool,
}

#[derive(Debug)]
struct Rule {
    path: Vec<Simple>,
    weight: usize,
    set: Rc<Vec<(String, String)>>,
}

#[derive(Debug, Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    vars: HashMap<String, String>,
}

fn media(query: &str) -> bool {
    query.split(',').any(|q| {
        q.split(" and ").all(|part| {
            let part = part.trim().trim_matches(['(', ')']).replace(' ', "");
            let dots = |v: &str| length(v, 16.0, 16.0).map_or(0.0, |l| l.of(PAGE_W));
            match part.split_once(':') {
                Some(("max-width", v)) => PAGE_W <= dots(v),
                Some(("min-width", v)) => PAGE_W >= dots(v),
                Some(("prefers-color-scheme", v)) => v == "light",
                Some(_) => false,
                None => matches!(part.as_str(), "screen" | "all" | "onlyscreen"),
            }
        })
    })
}

impl Sheet {
    pub fn parse(css: &str) -> Sheet {
        let mut sheet = Sheet::default();
        let mut plain = String::with_capacity(css.len());
        let mut rest = css;
        while let Some(i) = rest.find("/*") {
            plain.push_str(&rest[..i]);
            rest = rest[i..].find("*/").map_or("", |e| &rest[i + e + 2..]);
        }
        plain.push_str(rest);
        sheet.read(&plain, 0);
        for i in 0..sheet.rules.len() {
            let filled = sheet.rules[i].set.iter().map(|(n, v)| (n.clone(), sheet.fill(v))).collect();
            sheet.rules[i].set = Rc::new(filled);
        }
        sheet.rules.sort_by_key(|r| r.weight);
        sheet
    }

    fn read(&mut self, mut css: &str, depth: usize) {
        while let Some(open) = css.find('{') {
            let mut level = 0;
            let close = css[open..].char_indices().find(|&(_, c)| {
                level += (c == '{') as i32 - (c == '}') as i32;
                level == 0
            });
            let end = close.map_or(css.len(), |(i, _)| open + i);
            // `@import …;` before it.
            let head = css[..open].rsplit(';').next().unwrap_or("").trim();
            let body = &css[open + 1..end];
            css = css.get(end + 1..).unwrap_or("");
            if let Some(at) = head.strip_prefix('@') {
                let wanted = at.strip_prefix("media").is_some_and(media) || at.starts_with("supports") || at.starts_with("layer");
                if wanted && depth < 4 {
                    self.read(body, depth + 1);
                }
                continue;
            }
            let set: Vec<(String, String)> = declarations(body).collect();
            let set = Rc::new(set);
            for path in head.split(',').filter_map(selector) {
                // Variables of the page; others (a dark look to switch on) only if it has none.
                let page = path.len() == 1 && path[0].tag == "body" && path[0].classes.is_empty();
                for (n, v) in set.iter().filter(|(n, _)| n.starts_with("--")) {
                    if page || !self.vars.contains_key(n) {
                        self.vars.insert(n.clone(), v.clone());
                    }
                }
                let weight = path.iter().map(|s| 100 * !s.id.is_empty() as usize + 10 * (s.classes.len() + s.nth.is_some() as usize) + !s.tag.is_empty() as usize).sum();
                self.rules.push(Rule { path, weight, set: set.clone() });
            }
        }
    }

    /// `value` in small letters, with its `var(--x)` filled in.
    fn fill(&self, value: &str) -> String {
        let mut v = value.to_string();
        for _ in 0..8 {
            let Some(i) = v.find("var(") else { break };
            let mut level = 0;
            let end = v[i + 3..].char_indices().find(|&(_, c)| {
                level += (c == '(') as i32 - (c == ')') as i32;
                level == 0
            });
            let Some((len, _)) = end else { break };
            let inside = &v[i + 4..i + 3 + len];
            let (name, other) = inside.split_once(',').unwrap_or((inside, ""));
            let new = self.vars.get(name.trim()).map_or(other.trim(), String::as_str).to_string();
            v.replace_range(i..i + 4 + len, &new);
        }
        v.to_ascii_lowercase()
    }

    /// The look of the last element of `path`, inside one that looks like `parent`. `root` is
    /// the size of normal text.
    pub fn style(&self, parent: &Style, path: &[Step], root: f32) -> Style {
        let node = path[path.len() - 1].node;
        let mut s = parent.child();
        s.start(&node.tag, root);
        for r in &self.rules {
            if matches(&r.path, path) {
                for (n, v) in r.set.iter() {
                    s.set(n, v, parent.size, root);
                }
            }
        }
        for (name, value) in &node.attrs {
            match name.as_str() {
                "align" => s.set("text-align", value, parent.size, root),
                "width" => s.set("width", value, parent.size, root),
                "style" => declarations(value).for_each(|(n, v)| s.set(&n, &self.fill(&v), parent.size, root)),
                _ => {}
            }
        }
        // What is inside stands on this.
        if let Some(back) = s.back {
            s.on = back.grey();
        }
        s
    }
}

fn declarations(body: &str) -> impl Iterator<Item = (String, String)> + '_ {
    body.split(';').filter_map(|d| {
        let (name, value) = d.split_once(':')?;
        let value = value.trim().trim_end_matches("!important").trim();
        let name = name.trim();
        // Variables keep their capitals.
        Some((if name.starts_with("--") { name.into() } else { name.to_ascii_lowercase() }, value.into()))
    })
}

/// `None` for selectors that are not known here (`:hover`, `[type]`, `+`).
fn selector(text: &str) -> Option<Vec<Simple>> {
    let mut path = Vec::new();
    let mut child = false;
    for word in text.replace('>', " > ").split_whitespace() {
        if word == ">" {
            child = true;
            continue;
        }
        let mut s = Simple { child: std::mem::take(&mut child), ..Default::default() };
        let mut rest = word;
        while !rest.is_empty() {
            let kind = rest.chars().next().filter(|c| ".#:*".contains(*c));
            let from = kind.map_or(0, char::len_utf8);
            let len = match rest[from..].find(['.', '#', ':', '[', '+', '~', '*', '(']) {
                _ if kind == Some('*') => 0,
                // `nth-child(2n+1)`
                Some(i) if rest[from + i..].starts_with('(') => rest[from..].find(')').map_or(rest.len() - from, |e| e + 1),
                i => i.unwrap_or(rest.len() - from),
            };
            let name = rest[from..from + len].to_string();
            rest = &rest[from + len..];
            match kind {
                Some('*') => {}
                _ if name.is_empty() => return None,
                Some('.') => s.classes.push(name),
                Some('#') => s.id = name,
                Some(_) => match name.as_str() {
                    "root" => s.tag = "body".into(),
                    "first-child" => s.nth = Some((0, 1)),
                    "last-child" => s.nth = Some((0, 0)),
                    _ => {
                        s.nth = Some(match name.strip_prefix("nth-child(")?.strip_suffix(')')? {
                            "even" | "2n" => (2, 0),
                            "odd" | "2n+1" => (2, 1),
                            n => (0, n.parse().ok()?),
                        })
                    }
                },
                None => s.tag = if name.eq_ignore_ascii_case("html") { "body".into() } else { name.to_ascii_lowercase() },
            }
        }
        path.push(s);
    }
    (!path.is_empty()).then_some(path)
}

fn matches(rule: &[Simple], path: &[Step]) -> bool {
    let (Some((last, before)), Some((step, above))) = (rule.split_last(), path.split_last()) else { return false };
    let n = step.node;
    let nth = |(a, b): (usize, usize)| match (a, b) {
        (0, 0) => step.index + 1 == step.count,
        (0, b) => step.index + 1 == b,
        (a, b) => (step.index + 1) % a == b % a,
    };
    let fits = (last.tag.is_empty() || last.tag == n.tag)
        && (last.id.is_empty() || n.attr("id") == Some(&last.id))
        && last.classes.iter().all(|c| n.attr("class").is_some_and(|all| all.split_whitespace().any(|x| x == c)))
        && last.nth.is_none_or(nth);
    fits && match before {
        [] => true,
        _ if last.child => matches(before, above),
        _ => (1..=above.len()).rev().any(|i| matches(before, &above[..i])),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Dots(f32),
    /// Of what is around it.
    Part(f32),
}

impl Length {
    pub fn of(self, room: f32) -> f32 {
        match self {
            Length::Dots(d) => d,
            Length::Part(p) => p * room,
        }
    }
}

fn length(v: &str, em: f32, root: f32) -> Option<Length> {
    let v = v.trim();
    let split = v.find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c))).unwrap_or(v.len());
    let n: f32 = v[..split].parse().ok()?;
    Some(match &v[split..] {
        "" | "px" => Length::Dots(n),
        "pt" => Length::Dots(n * 4.0 / 3.0),
        "em" => Length::Dots(n * em),
        "ch" | "ex" => Length::Dots(n * em / 2.0),
        "rem" => Length::Dots(n * root),
        "%" | "vw" => Length::Part(n / 100.0),
        _ => return None,
    })
}

/// `a b(c, d) e` in its three words.
pub fn words(v: &str) -> Vec<&str> {
    let (mut out, mut level, mut from) = (Vec::new(), 0, 0);
    for (i, c) in v.char_indices().chain([(v.len(), ' ')]) {
        level += (c == '(') as i32 - (c == ')') as i32;
        if c.is_whitespace() && level <= 0 {
            if i > from {
                out.push(&v[from..i]);
            }
            from = i + c.len_utf8().min(v.len() - i);
        }
    }
    out
}

/// A colour as a grey over white paper; `None` for one that is not known or lets all through.
fn grey(v: &str) -> Option<u8> {
    const NAMES: [(&str, u32); 30] = [
        ("black", 0), ("white", 0xffffff), ("gray", 0x808080), ("grey", 0x808080), ("lightgray", 0xd3d3d3), ("lightgrey", 0xd3d3d3), ("darkgray", 0xa9a9a9), ("silver", 0xc0c0c0),
        ("red", 0xff0000), ("darkred", 0x8b0000), ("crimson", 0xdc143c), ("tomato", 0xff6347), ("orange", 0xffa500), ("darkorange", 0xff8c00), ("gold", 0xffd700), ("yellow", 0xffff00),
        ("green", 0x008000), ("darkgreen", 0x006400), ("lime", 0x00ff00), ("teal", 0x008080), ("cyan", 0x00ffff), ("blue", 0x0000ff), ("navy", 0x000080), ("steelblue", 0x4682b4),
        ("lightblue", 0xadd8e6), ("royalblue", 0x4169e1), ("purple", 0x800080), ("pink", 0xffc0cb), ("brown", 0xa52a2a), ("whitesmoke", 0xf5f5f5),
    ];
    let v = v.trim().to_ascii_lowercase();
    let (r, g, b, a) = if let Some(hex) = v.strip_prefix('#') {
        let digit = |i: usize| hex.get(i..i + 1).and_then(|d| u32::from_str_radix(d, 16).ok());
        let short = hex.len() < 6;
        let part = |i: usize| if short { digit(i).map(|d| d * 17) } else { Some(digit(i * 2)? * 16 + digit(i * 2 + 1)?) };
        (part(0)? as f32, part(1)? as f32, part(2)? as f32, part(3).map_or(1.0, |a| a as f32 / 255.0))
    } else if let Some((kind, inside)) = v.split_once('(') {
        let part = |s: &str| s.strip_suffix('%').map_or_else(|| s.trim_end_matches("deg").parse().ok(), |p| p.parse::<f32>().ok().map(|p| p / 100.0));
        let parts: Vec<f32> = inside.trim_end_matches(')').split([',', ' ', '/']).filter(|s| !s.is_empty()).map(part).collect::<Option<_>>()?;
        let a = parts.get(3).copied().unwrap_or(1.0);
        match (kind, parts.get(..3)?) {
            ("rgb" | "rgba", &[r, g, b]) => (r, g, b, a),
            ("hsl" | "hsla", &[h, s, l]) => {
                let part = |n: f32| {
                    let k = (n + h / 30.0).rem_euclid(12.0);
                    255.0 * (l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
                };
                (part(0.0), part(8.0), part(4.0), a)
            }
            _ => return None,
        }
    } else {
        let c = NAMES.iter().find(|(n, _)| *n == v)?.1;
        ((c >> 16) as f32, (c >> 8 & 255) as f32, (c & 255) as f32, 1.0)
    };
    let light = 0.3 * r + 0.59 * g + 0.11 * b;
    (a > 0.02).then_some((255.0 - (255.0 - light) * a.min(1.0)).clamp(0.0, 255.0) as u8)
}

/// The colour in a longer value (`1px solid red`), or the middle of those in a gradient.
fn find_grey(v: &str) -> Option<u8> {
    let lower = v.to_ascii_lowercase();
    if let Some((_, inside)) = lower.split_once("gradient(") {
        let spaced = inside.replace(',', ", ");
        let found: Vec<u32> = words(&spaced).iter().filter_map(|w| grey(w.trim_matches([',', ')']))).map(u32::from).collect();
        return (!found.is_empty()).then(|| (found.iter().sum::<u32>() / found.len() as u32) as u8);
    }
    words(&lower).iter().find_map(|w| grey(w))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Show {
    #[default]
    Inline,
    Block,
    Flex,
    Grid,
    None,
}

impl Show {
    /// The same for an element that is a column.
    pub fn boxed(self) -> Show {
        if self == Show::Inline { Show::Block } else { self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Align {
    #[default]
    Start,
    Middle,
    End,
    /// Rows only: the free space goes between.
    Between,
}

/// How an element looks. Four values stand for top, right, bottom and left.
#[derive(Clone, Debug, Default)]
pub struct Style {
    // Handed down to what is inside.
    pub size: f32,
    /// From line to line, in text sizes.
    pub leading: f32,
    /// Arabic: from the right.
    pub rtl: bool,
    pub chip: Option<Chip>,
    pub bold: bool,
    pub code: bool,
    pub slant: bool,
    pub under: bool,
    pub struck: bool,
    pub upper: bool,
    pub soft: bool,
    /// Without bullets or numbers.
    pub bare: bool,
    pub in_list: bool,
    pub align: Align,
    pub ink: Option<u8>,
    /// The grey behind it.
    pub on: u8,
    /// Raised (or lowered) letters.
    pub up: i32,
    // Its own.
    pub show: Show,
    pub margin: [i32; 4],
    pub center: bool,
    pub pad: [i32; 4],
    pub border: [i32; 4],
    pub edge: Tone,
    pub radius: i32,
    pub back: Option<Tone>,
    pub width: Option<Length>,
    pub max_width: Option<Length>,
    pub min_width: Option<Length>,
    pub height: i32,
    pub gap: i32,
    pub columns: Option<Rc<str>>,
    pub down: bool,
    pub wrap: bool,
    pub level: bool,
    pub spread: Align,
    pub grow: f32,
    pub basis: Option<Length>,
    pub span: usize,
    /// The border and the rule under a heading are the sheet's own, not the file's.
    pub own_border: bool,
}

impl Style {
    pub fn root(size: f32) -> Style {
        Style { size, leading: 1.42, on: 255, show: Show::Block, ..Default::default() }
    }

    fn child(&self) -> Style {
        Style {
            size: self.size,
            leading: self.leading,
            rtl: self.rtl,
            chip: self.chip,
            bold: self.bold,
            code: self.code,
            slant: self.slant,
            under: self.under,
            struck: self.struck,
            upper: self.upper,
            soft: self.soft,
            bare: self.bare,
            in_list: self.in_list,
            align: self.align,
            ink: self.ink,
            on: self.on,
            up: self.up,
            ..Default::default()
        }
    }

    /// Text on `on`: never too pale to read on this screen.
    pub fn tone(&self) -> Tone {
        match self.ink {
            None if self.on < 128 => Tone::Grey(255),
            None if self.soft => Tone::Soft,
            None => Tone::Ink,
            Some(g) if self.on < 128 => Tone::Grey(g.max(200)),
            Some(g) => Tone::Grey(g.min(85)),
        }
    }

    /// The look of `tag` before the file has its say.
    fn start(&mut self, tag: &str, root: f32) {
        let em = |n: f32| (n * root) as i32;
        let block = |s: &mut Style, below: f32| {
            s.show = Show::Block;
            s.margin[2] = em(below);
        };
        match tag {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                block(self, 0.5);
                let big = matches!(tag, "h1" | "h2");
                self.margin[0] = em(if big { 1.1 } else { 0.8 });
                self.size = root * match tag {
                    "h1" => 1.6,
                    "h2" => 1.3,
                    "h3" => 1.1,
                    _ => 1.0,
                };
                (self.bold, self.own_border, self.leading) = (true, big, 1.25);
            }
            "p" => block(self, 0.6),
            "ul" | "ol" => {
                block(self, if self.in_list { 0.2 } else { 0.6 });
                self.margin[0] = em(0.2);
                self.pad[3] = em(1.5);
                self.in_list = true;
            }
            "li" => block(self, 0.2),
            "dl" => block(self, 0.6),
            "dt" | "summary" | "legend" => {
                block(self, 0.1);
                self.bold = true;
            }
            "dd" => {
                block(self, 0.3);
                self.pad[3] = em(1.5);
            }
            "blockquote" => {
                block(self, 0.6);
                (self.border[3], self.edge, self.soft, self.own_border) = (3, Tone::Soft, true, true);
                self.pad[3] = em(0.6);
            }
            "pre" => {
                block(self, 0.7);
                (self.code, self.bold) = (true, false);
                self.size = (root * 0.86).round();
                (self.pad, self.back) = ([8, 10, 8, 10], Some(Tone::Shade));
            }
            "table" => block(self, 0.7),
            "td" | "th" => {
                self.show = Show::Block;
                self.size = (self.size * 0.86).round();
                (self.pad, self.border, self.own_border, self.leading) = ([4, 7, 4, 7], [1; 4], true, 1.35);
                if tag == "th" {
                    (self.bold, self.back, self.border[2]) = (true, Some(Tone::Shade), 2);
                }
            }
            "hr" => {
                block(self, 0.9);
                (self.margin[0], self.own_border) = (em(0.9), true);
            }
            "img" => block(self, 0.4),
            SNIPPET => {
                block(self, 0.7);
                (self.pad, self.border, self.edge) = ([12; 4], [1; 4], Tone::Soft);
            }
            "figcaption" | "caption" => {
                block(self, 0.3);
                (self.align, self.size) = (Align::Middle, root * 0.85);
            }
            "center" => (self.show, self.align) = (Show::Block, Align::Middle),
            "body" | "div" | "section" | "article" | "main" | "header" | "footer" | "nav" | "aside" | "figure" | "details" | "form" | "fieldset" | "address" | "thead" | "tbody"
            | "tfoot" | "tr" => self.show = Show::Block,
            "b" | "strong" => self.bold = true,
            "i" | "em" | "cite" | "var" | "dfn" => self.slant = true,
            "u" | "ins" => self.under = true,
            "s" | "del" | "strike" => self.struck = true,
            "kbd" => (self.size, self.pad, self.border, self.radius) = (self.size * 0.85, [1, 5, 1, 5], [1; 4], 4),
            "button" => (self.back, self.pad, self.border, self.radius) = (Some(Tone::Shade), [3, 10, 3, 10], [1; 4], 5),
            "code" | "samp" | "tt" => (self.code, self.size) = (true, self.size * 0.92),
            "small" => self.size *= 0.85,
            "sup" => (self.up, self.size) = ((self.size * 0.35) as i32, self.size * 0.7),
            "sub" => (self.up, self.size) = (-(self.size * 0.12) as i32, self.size * 0.7),
            "mark" => self.back = Some(Tone::Shade),
            "script" | "style" | "svg" | "title" | "template" | "noscript" | "iframe" | "canvas" | "video" | "audio" | "textarea" | "select" | "meta" | "link" => self.show = Show::None,
            _ => {}
        }
    }

    /// One declaration of the file. `em` is the size of the text around it.
    fn set(&mut self, name: &str, v: &str, em: f32, root: f32) {
        let own = self.size;
        let len = |v: &str| length(v, own, root);
        let dots = |v: &str| len(v).map(|l| l.of(PAGE_W).clamp(0.0, 400.0) as i32);
        let four = |v: &str| {
            let n: Vec<i32> = words(v).iter().map(|w| dots(w).unwrap_or(0)).collect();
            let at = |i: usize| n.get(i).copied();
            let top = at(0).unwrap_or(0);
            let right = at(1).unwrap_or(top);
            [top, right, at(2).unwrap_or(top), at(3).unwrap_or(right)]
        };
        let side = |name: &str| ["top", "right", "bottom", "left"].iter().position(|s| name.ends_with(s));
        if name.starts_with("border") && name != "border-radius" && name != "border-collapse" && name != "border-spacing" && self.own_border {
            (self.border, self.own_border, self.edge) = ([0; 4], false, Tone::Ink);
        }
        match name {
            "display" => {
                self.show = match v {
                    "none" => Show::None,
                    "flex" => Show::Flex,
                    "grid" => Show::Grid,
                    "inline" => Show::Inline,
                    "inline-block" | "inline-flex" => self.show,
                    _ => Show::Block,
                }
            }
            "visibility" if v == "hidden" => self.show = Show::None,
            "font-size" => {
                // Dots in the file count from a browser's 16 for normal text.
                self.size = match length(v, em, root) {
                    Some(Length::Dots(d)) if v.ends_with("px") || v.ends_with("pt") => d * root / 16.0,
                    Some(Length::Dots(d)) => d,
                    Some(Length::Part(p)) if v.ends_with('%') => p * em,
                    _ => self.size,
                }
                .clamp(root * 0.6, root * 2.4)
            }
            "font-weight" => self.bold = v.starts_with("bold") || v.parse().is_ok_and(|n: u32| n >= 600),
            "font-style" => self.slant = v == "italic" || v == "oblique",
            "font-family" => self.code = v.contains("mono") || v.contains("courier") || v.contains("consolas"),
            "text-decoration" | "text-decoration-line" => (self.under, self.struck) = (v.contains("underline"), v.contains("line-through")),
            "text-transform" => self.upper = v == "uppercase",
            "text-align" => {
                self.align = match v {
                    "center" => Align::Middle,
                    "right" | "end" => Align::End,
                    _ => Align::Start,
                }
            }
            "color" => self.ink = grey(v).or(self.ink),
            // The palest greys cannot be told from white on this screen.
            "background" | "background-color" => self.back = find_grey(v).map(|g| Tone::Grey(if g < 253 { g.min(238) } else { g })),
            "list-style" | "list-style-type" => self.bare = v.contains("none"),
            "margin" => {
                self.margin = four(v);
                self.center = words(v).get(1).is_some_and(|w| *w == "auto") || v == "auto";
            }
            "margin-left" | "margin-right" if v == "auto" => self.center = true,
            "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
                if let Some(i) = side(name) {
                    self.margin[i] = dots(v).unwrap_or(0);
                }
            }
            "padding" => self.pad = four(v),
            "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
                if let Some(i) = side(name) {
                    self.pad[i] = dots(v).unwrap_or(0);
                }
            }
            "border-radius" => self.radius = words(v).first().and_then(|w| dots(w)).unwrap_or(0).min(24),
            "border-width" => self.border = four(v).map(|w| w.min(8)),
            // Pale lines cannot be seen on this screen.
            "border-color" => self.edge = find_grey(v).map_or(self.edge, |g| Tone::Grey(g.min(153))),
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let none = v.contains("none") || v == "0";
                let w = if none { 0 } else { words(v).iter().find_map(|w| dots(w)).unwrap_or(1).clamp(1, 8) };
                match side(name) {
                    Some(i) => self.border[i] = w,
                    None => self.border = [w; 4],
                }
                if let Some(g) = find_grey(v) {
                    self.edge = Tone::Grey(g.min(153));
                }
            }
            "width" => self.width = len(v),
            "max-width" => self.max_width = len(v),
            "min-width" => self.min_width = len(v),
            "line-height" => {
                self.leading = match len(v) {
                    Some(Length::Dots(d)) if v.ends_with(|c: char| c.is_ascii_digit() || c == '.') => d,
                    Some(Length::Dots(d)) => d / own,
                    Some(Length::Part(p)) => p,
                    None => 1.42,
                }
                .clamp(1.1, 2.2)
            }
            "height" | "min-height" if !v.ends_with(['%', 'h']) => self.height = dots(v).unwrap_or(0),
            "gap" | "grid-gap" | "column-gap" => self.gap = words(v).last().and_then(|w| dots(w)).unwrap_or(0),
            "grid-template-columns" => self.columns = Some(v.into()),
            "grid-column" => {
                self.span = match v.strip_prefix("span ") {
                    Some(n) => n.trim().parse().unwrap_or(1),
                    None if v.replace(' ', "") == "1/-1" => usize::MAX,
                    None => 1,
                }
            }
            "flex-direction" => self.down = v.starts_with("column"),
            "flex-wrap" => self.wrap = v == "wrap",
            "align-items" => self.level = v == "center",
            "justify-content" => {
                self.spread = match v {
                    "center" => Align::Middle,
                    "flex-end" | "end" | "right" => Align::End,
                    _ if v.starts_with("space") => Align::Between,
                    _ => Align::Start,
                }
            }
            "flex" | "flex-grow" => {
                let parts = words(v);
                self.grow = parts.first().and_then(|n| n.parse().ok()).unwrap_or(0.0);
                if name == "flex" && self.grow > 0.0 {
                    self.basis = parts.get(2).map_or(Some(Length::Dots(0.0)), |b| len(b));
                }
            }
            "flex-basis" => self.basis = len(v),
            _ => {}
        }
    }
}

/// The widths of a grid's columns in `room`: `1fr 2fr`, `100px auto`,
/// `repeat(auto-fit, minmax(150px, 1fr))`. At least one.
pub fn tracks(text: &str, room: i32, gap: i32, root: f32) -> Vec<i32> {
    /// Dots it has anyway, and its share of the rest.
    fn read(text: &str, room: f32, gap: f32, root: f32, out: &mut Vec<(f32, f32)>) {
        for w in words(text) {
            let dots = |v: &str| length(v, root, root).map_or(0.0, |l| l.of(room).max(0.0));
            let share = |v: &str| v.trim().strip_suffix("fr").map_or(1.0, |n| n.parse().unwrap_or(1.0));
            let inside = |name: &str| w.strip_prefix(name)?.strip_suffix(')')?.split_once(',');
            if let Some((n, what)) = inside("repeat(") {
                let mut one = Vec::new();
                read(what, room, gap, root, &mut one);
                let least: f32 = one.iter().map(|t| t.0.max(20.0) + gap).sum();
                let n = n.trim().parse().unwrap_or(((room + gap) / least.max(1.0)) as usize);
                (0..n.clamp(1, 24)).for_each(|_| out.extend(&one));
            } else if let Some((least, most)) = inside("minmax(") {
                out.push((dots(least), if length(most, root, root).is_some() { 0.0 } else { share(most) }));
            } else if length(w, root, root).is_some() {
                out.push((dots(w), 0.0));
            } else {
                out.push((0.0, share(w)));
            }
        }
    }
    let (mut tracks, gap, all) = (Vec::new(), gap as f32, room as f32);
    read(text, all, gap, root, &mut tracks);
    tracks.truncate(24);
    if tracks.is_empty() {
        tracks.push((0.0, 1.0));
    }
    let room = (all - gap * (tracks.len() - 1) as f32).max(tracks.len() as f32);
    let fixed: f32 = tracks.iter().filter(|t| t.1 == 0.0).map(|t| t.0).sum();
    let shares: f32 = tracks.iter().map(|t| t.1).sum();
    let each = if shares > 0.0 { (room - fixed).max(0.0) / shares } else { 0.0 };
    let widths: Vec<f32> = tracks.iter().map(|t| if t.1 == 0.0 { t.0 } else { (each * t.1).max(t.0) }).collect();
    let scale = (room / widths.iter().sum::<f32>().max(1.0)).min(1.0);
    widths.iter().map(|w| ((w * scale) as i32).max(1)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::dom::read;
    use super::*;

    /// The style of the first element with the text `x`.
    fn styled(html: &str) -> Style {
        fn find<'a>(sheet: &Sheet, parent: &Style, path: &mut Vec<Step<'a>>, node: &'a Node) -> Option<Style> {
            let count = node.kids.iter().filter(|k| !k.tag.is_empty()).count();
            let mut index = 0;
            for k in &node.kids {
                if k.tag.is_empty() {
                    if k.text == "x" {
                        return Some(parent.clone());
                    }
                    continue;
                }
                path.push(Step { node: k, index, count });
                index += 1;
                let s = sheet.style(parent, path, 20.0);
                if let Some(s) = find(sheet, &s, path, k) {
                    return Some(s);
                }
                path.pop();
            }
            None
        }
        let d = read(html, true);
        let root = Style::root(20.0);
        find(&Sheet::parse(&d.css), &root, &mut vec![Step { node: &d.root, index: 0, count: 1 }], &d.root).unwrap()
    }

    #[test]
    fn the_stronger_rule_wins() {
        let css = "<style>/* p { color: white } */ #a { color: #000 } .c { color: rgb(255, 255, 255); font-weight: 700 } p { color: gray !important }</style>\n\n";
        assert_eq!(styled(&format!("{css}<p class=\"b c\" id=\"a\">x</p>")).ink, Some(0));
        assert_eq!(styled(&format!("{css}<p class=\"b c\">x</p>")).ink, Some(255));
        assert_eq!(styled(&format!("{css}<p>x</p>")).ink, Some(128));
        assert_eq!(styled(&format!("{css}<p id=a style=\"color:white\">x</p>")).ink, Some(255));
        assert!(styled(&format!("{css}<div class=c><b>x</b></div>")).bold);
    }

    #[test]
    fn selectors_follow_the_tree() {
        let css = |s: &str| format!("<style>{s} {{ text-align: center }}</style>\n\n<div class=a><ul><li>1</li><li>x</li></ul></div>");
        for yes in [".a li", ".a > ul > li", "li:last-child", "li:nth-child(even)", "li:nth-child(2n)", "li:nth-child(2)", "b, li", "html li", "*", "div.a ul li"] {
            assert_eq!(styled(&css(yes)).align, Align::Middle, "{yes}");
        }
        for no in [".a > li", "li:first-child", ".b li", "li:hover", "li::before", "li + b", "li:nth-child(2n+1)", "li[a]", ".a.b li"] {
            assert_eq!(styled(&css(no)).align, Align::Start, "{no}");
        }
    }

    #[test]
    fn variables_and_media() {
        let s = styled("<style>:root { --Pad: 10px; --edge: 2px solid var(--none, #333) } p { padding: var(--Pad) 5px; border: var(--edge) }\n@media (min-width: 900px) { p { padding: 99px } }\n@media (max-width: 700px) { p { margin: 0 auto } }</style>\n\n<p>x</p>");
        assert_eq!((s.pad, s.border, s.edge), ([10, 5, 10, 5], [2; 4], Tone::Grey(51)));
        assert!(s.center && s.margin == [0; 4]);
    }

    #[test]
    fn colours_are_greys_that_can_be_read() {
        assert_eq!([grey("#fff"), grey("#000000"), grey("rgba(0,0,0,.5)"), grey("transparent"), grey("hsl(0, 0%, 50%)")], [Some(255), Some(0), Some(127), None, Some(127)]);
        assert_eq!(find_grey("linear-gradient(90deg, #000 0%, #fff)"), Some(127));
        let on = |css: &str| styled(&format!("<div style=\"{css}\">x</div>")).tone();
        assert_eq!(on("color:#ccc"), Tone::Grey(85), "too pale on paper");
        assert_eq!(on("background:#111"), Tone::Grey(255), "black on black");
        assert_eq!(on("background:#111;color:#555"), Tone::Grey(200));
    }

    #[test]
    fn a_border_of_the_file_replaces_ours() {
        let s = styled("<table><tr><td style=\"border-bottom: 1px solid #ddd\">x</td></tr></table>");
        assert_eq!((s.border, s.edge), ([0, 0, 1, 0], Tone::Grey(153)));
    }

    #[test]
    fn grids_share_the_room() {
        let t = |s| tracks(s, 520, 20, 20.0);
        assert_eq!(t("1fr 1fr"), [250, 250]);
        assert_eq!(t("100px 1fr"), [100, 400]);
        assert_eq!(t("repeat(auto-fit, minmax(150px, 1fr))"), [160; 3]);
        assert_eq!(t("repeat(2, 1fr 3fr)"), [57, 172, 57, 172]);
        assert_eq!(t("minmax(0, 1fr) auto"), [250, 250]);
        assert_eq!(t("900px 100px"), [450, 50], "never wider than the sheet");
        assert_eq!(t("none"), [520]);
        for odd in ["", "repeat(", "repeat(0, )", "repeat(99999, 1fr)", "minmax(1fr)", "-5px", "0px 0px"] {
            let w = t(odd);
            assert!(!w.is_empty() && w.iter().all(|w| *w > 0), "{odd}: {w:?}");
        }
    }

    #[test]
    fn broken_css_is_left_out() {
        for css in ["p {", "}", "{}", "p { color }", "@media", "@media {", "p { color: var(--a }", "p { color: var(--a) }", "é { ü: ö }", "p { padding: 1é }", "p { color: #é1 }", "p{color:rgb(}", "a >", ">", ". {}", "/*"] {
            styled(&format!("<style>{css}</style>\n\n<p>x</p>"));
        }
    }
}
