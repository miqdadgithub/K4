//! A Markdown file as a tree of HTML elements. HTML written in the file joins the same tree,
//! so `<div class="card">` can hold Markdown, and its `<style>` blocks are collected.
use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::borrow::Cow;

#[derive(Debug, Default)]
pub struct Node {
    /// The element's name in small letters; empty for text.
    pub tag: Cow<'static, str>,
    pub text: String,
    pub attrs: Vec<(String, String)>,
    /// Where it starts in the file.
    pub at: usize,
    pub kids: Vec<Node>,
}

impl Node {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// All the text in it.
    pub fn all_text(&self, out: &mut String) {
        out.push_str(&self.text);
        for k in &self.kids {
            k.all_text(out);
        }
    }
}

pub struct Document {
    /// Its tag is `body`.
    pub root: Node,
    /// The styles of the document, and those of its HTML snippets.
    pub css: String,
    pub snippet_css: String,
    /// It has HTML or CSS that can be run.
    pub runs: bool,
}

/// The tag of an HTML snippet that is shown as its result.
pub const SNIPPET: &str = "snippet";
/// Elements that hold nothing.
const VOID: [&str; 9] = ["br", "hr", "img", "input", "meta", "link", "col", "source", "wbr"];
/// Elements whose text is not HTML, or cannot be shown here.
const RAW: [&str; 12] = ["style", "script", "title", "svg", "template", "noscript", "iframe", "canvas", "video", "audio", "textarea", "select"];
const DEEPEST: usize = 48;
const PAGE: [&str; 3] = ["html", "head", "!doctype"];

struct Tree {
    /// The elements not closed yet, the root first.
    open: Vec<Node>,
    /// A snippet cannot close what is around it.
    floor: usize,
    css: String,
    snippet_css: String,
    fenced_css: String,
    snippets: bool,
    runs: bool,
    /// Show results instead of code.
    run: bool,
    /// The HTML or code block being read, and where it starts.
    html: Option<(String, usize)>,
    code: Option<(String, String, usize)>,
    /// How the columns of the table being read are aligned.
    columns: Vec<Alignment>,
    /// Inside the settings block at the top of the file.
    skip: bool,
}

/// `run`: styles are used and HTML and CSS snippets give their result; else their code is shown.
pub fn read(text: &str, run: bool) -> Document {
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let root = Node { tag: "body".into(), ..Default::default() };
    let mut t = Tree {
        open: vec![root],
        floor: 0,
        css: String::new(),
        snippet_css: String::new(),
        fenced_css: String::new(),
        snippets: false,
        runs: false,
        run,
        html: None,
        code: None,
        columns: Vec::new(),
        skip: false,
    };
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        t.event(event, range.start);
    }
    t.close_to(1);
    // CSS snippets style the HTML snippets, or without any the document.
    let fenced = std::mem::take(&mut t.fenced_css);
    if t.snippets { &mut t.snippet_css } else { &mut t.css }.push_str(&fenced);
    let root = t.open.pop().unwrap_or_default();
    Document { root, css: t.css, snippet_css: t.snippet_css, runs: t.runs }
}

impl Tree {
    fn event(&mut self, event: Event, at: usize) {
        if let (Some((html, _)), Event::Html(t)) = (&mut self.html, &event) {
            html.push_str(t);
            return;
        }
        match event {
            Event::End(TagEnd::MetadataBlock(_)) => self.skip = false,
            _ if self.skip => {}
            Event::Start(tag) => self.start(tag, at),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => match &mut self.code {
                Some((_, code, _)) => code.push_str(&t),
                None => self.text(&t, at),
            },
            Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                self.open("code", at);
                self.text(&t, at);
                self.close("code");
            }
            Event::SoftBreak => self.text(" ", at),
            Event::HardBreak => self.empty("br", at),
            Event::Html(t) | Event::InlineHtml(t) => self.html(&t, at),
            Event::Rule => self.empty("hr", at),
            Event::TaskListMarker(done) => {
                self.empty("input", at);
                let kids = &mut self.top().kids;
                if let Some(n) = kids.last_mut() {
                    n.attrs.push(("tick".into(), if done { "x" } else { "" }.into()));
                }
            }
            Event::FootnoteReference(_) => {}
        }
    }

    fn start(&mut self, tag: Tag, at: usize) {
        let name = match tag {
            Tag::Paragraph => "p",
            Tag::Heading { level, .. } => ["h1", "h2", "h3", "h4", "h5", "h6"][level as usize - 1],
            Tag::BlockQuote(_) => "blockquote",
            Tag::CodeBlock(kind) => {
                let lang = if let CodeBlockKind::Fenced(l) = kind { l.split_whitespace().next().unwrap_or("").to_lowercase() } else { String::new() };
                self.code = Some((lang, String::new(), at));
                return;
            }
            Tag::HtmlBlock => {
                self.html = Some((String::new(), at));
                return;
            }
            Tag::List(first) => {
                let list = self.open(if first.is_some() { "ol" } else { "ul" }, at);
                if let Some(n) = first {
                    list.attrs.push(("start".into(), n.to_string()));
                }
                return;
            }
            Tag::Item => "li",
            Tag::Table(columns) => {
                self.columns = columns;
                "table"
            }
            Tag::TableHead => {
                self.open("thead", at);
                "tr"
            }
            Tag::TableRow => {
                if self.top().tag == "table" {
                    self.open("tbody", at);
                }
                "tr"
            }
            Tag::TableCell => {
                let column = self.top().kids.len();
                let align = match self.columns.get(column) {
                    Some(Alignment::Center) => "center",
                    Some(Alignment::Right) => "right",
                    _ => "",
                };
                let tag = if self.open.iter().any(|n| n.tag == "thead") { "th" } else { "td" };
                let cell = self.open(tag, at);
                if !align.is_empty() {
                    cell.attrs.push(("align".into(), align.into()));
                }
                return;
            }
            Tag::Emphasis => "em",
            Tag::Strong => "strong",
            Tag::Strikethrough => "del",
            Tag::Link { .. } => "a",
            Tag::Image { dest_url, .. } => {
                self.open("img", at).attrs.push(("src".into(), dest_url.to_string()));
                return;
            }
            Tag::MetadataBlock(_) => {
                self.skip = true;
                return;
            }
            _ => "div",
        };
        self.open(name, at);
    }

    fn end(&mut self, tag: TagEnd) {
        let name = match tag {
            TagEnd::Paragraph => "p",
            TagEnd::Heading(level) => ["h1", "h2", "h3", "h4", "h5", "h6"][level as usize - 1],
            TagEnd::BlockQuote(_) => "blockquote",
            TagEnd::CodeBlock => return self.end_code(),
            TagEnd::HtmlBlock => {
                if let Some((html, at)) = self.html.take() {
                    self.html(&html, at);
                }
                return;
            }
            TagEnd::List(true) => "ol",
            TagEnd::List(false) => "ul",
            TagEnd::Item => "li",
            TagEnd::Table => "table",
            TagEnd::TableHead => "thead",
            TagEnd::TableRow => "tr",
            TagEnd::TableCell => if self.open.iter().any(|n| n.tag == "thead") { "th" } else { "td" },
            TagEnd::Emphasis => "em",
            TagEnd::Strong => "strong",
            TagEnd::Strikethrough => "del",
            TagEnd::Link => "a",
            TagEnd::Image => "img",
            _ => "div",
        };
        self.close(name);
    }

    fn end_code(&mut self) {
        let Some((lang, code, at)) = self.code.take() else { return };
        let runnable = matches!(lang.as_str(), "html" | "css");
        self.runs |= runnable;
        match lang.as_str() {
            "css" if self.run => self.fenced_css.push_str(&code),
            "html" if self.run => {
                self.snippets = true;
                self.open(SNIPPET, at);
                let floor = std::mem::replace(&mut self.floor, self.open.len());
                self.open("body", at);
                self.html(&code, at);
                self.close_to(self.floor);
                self.floor = floor;
                self.close(SNIPPET);
            }
            _ => {
                self.open("pre", at).text = code;
                self.close("pre");
            }
        }
    }

    fn top(&mut self) -> &mut Node {
        self.open.last_mut().expect("the root stays")
    }

    fn open(&mut self, tag: impl Into<Cow<'static, str>>, at: usize) -> &mut Node {
        // Beside the last one when they are nested too deep: each level takes memory while it is laid out.
        if self.open.len() >= DEEPEST {
            self.close_to((self.open.len() - 1).max(self.floor));
        }
        self.open.push(Node { tag: tag.into(), at, ..Default::default() });
        self.top()
    }

    fn empty(&mut self, tag: &'static str, at: usize) {
        self.top().kids.push(Node { tag: tag.into(), at, ..Default::default() });
    }

    fn text(&mut self, text: &str, at: usize) {
        match self.top().kids.last_mut() {
            Some(n) if n.tag.is_empty() => n.text.push_str(text),
            _ => self.top().kids.push(Node { text: text.into(), at, ..Default::default() }),
        }
    }

    /// Closes elements until `n` are open.
    fn close_to(&mut self, n: usize) {
        while self.open.len() > n.max(1) {
            if let Some(node) = self.open.pop() {
                self.top().kids.push(node);
            }
        }
    }

    /// Closes the last `tag` and what is still open inside it; nothing if there is none.
    fn close(&mut self, tag: &str) {
        if let Some(i) = self.open.iter().rposition(|n| n.tag == tag).filter(|&i| i >= self.floor) {
            self.close_to(i);
        }
    }

    /// Elements that end by themselves when `tag` starts.
    fn make_room(&mut self, tag: &str) {
        let ends: &[&str] = match tag {
            "li" => &["li"],
            "td" | "th" => &["td", "th"],
            "tr" => &["td", "th", "tr"],
            "dt" | "dd" => &["dt", "dd"],
            "p" | "div" | "ul" | "ol" | "table" | "h1" | "h2" | "h3" | "h4" | "section" | "pre" => &["p"],
            _ => return,
        };
        while self.open.len() > self.floor.max(1) && ends.contains(&self.open[self.open.len() - 1].tag.as_ref()) {
            self.close_to(self.open.len() - 1);
        }
    }

    fn html(&mut self, s: &str, at: usize) {
        let mut i = 0;
        while i < s.len() {
            let rest = &s[i..];
            if let Some(comment) = rest.strip_prefix("<!--") {
                i += 4 + comment.find("-->").map_or(comment.len(), |e| e + 3);
                continue;
            }
            let Some((name, closing, attrs, len)) = read_tag(rest) else {
                let first = rest.chars().next().map_or(1, char::len_utf8);
                let end = rest[first..].find('<').map_or(rest.len(), |e| e + first);
                self.text(&unescape(&rest[..end]), at + i);
                i += end;
                continue;
            };
            let start = at + i;
            i += len;
            if PAGE.contains(&name.as_str()) {
                continue;
            }
            self.runs |= !closing && (name == "style" || attrs.iter().any(|(n, _)| n == "style" || n == "class"));
            if closing {
                if name != "body" {
                    self.close(&name);
                }
                continue;
            }
            if name == "body" {
                // The snippet's own.
                if let Some(b) = self.open.iter_mut().rev().find(|n| n.tag == "body") {
                    b.attrs.extend(attrs);
                }
                continue;
            }
            if RAW.contains(&name.as_str()) {
                let end_tag = format!("</{name}");
                if let Some(end) = s[i..].to_ascii_lowercase().find(&end_tag) {
                    let inside = &s[i..i + end];
                    i += end + s[i + end..].find('>').map_or(s.len() - i - end, |e| e + 1);
                    if name == "style" && !self.run {
                        self.open("pre", start).text = inside.into();
                        self.close("pre");
                    } else if name == "style" {
                        if self.floor > 0 { &mut self.snippet_css } else { &mut self.css }.push_str(inside);
                    }
                    continue;
                }
            }
            self.make_room(&name);
            let void = VOID.contains(&name.as_str()) || s[..i].ends_with("/>");
            self.open(name, start).attrs = attrs;
            if void {
                self.close_to(self.open.len() - 1);
            }
        }
    }
}

/// The tag at the start of `s`: its name, whether it closes, its attributes and its length.
type Found = (String, bool, Vec<(String, String)>, usize);

fn read_tag(s: &str) -> Option<Found> {
    let inner = s.strip_prefix('<')?;
    let closing = inner.starts_with('/');
    let name_at = 1 + closing as usize;
    let name: String = s[name_at..].chars().take_while(|c| c.is_ascii_alphanumeric() || "-!:".contains(*c)).collect();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!') {
        return None;
    }
    let mut attrs = Vec::new();
    let mut i = name_at + name.len();
    loop {
        let rest = s[i..].trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        i = s.len() - rest.len();
        if rest.starts_with('>') {
            return Some((name.to_ascii_lowercase(), closing, attrs, i + 1));
        }
        let len = rest.find(|c: char| c.is_whitespace() || "=>/".contains(c))?.max(1);
        let key = rest.get(..len)?.to_ascii_lowercase();
        i += len;
        let after = s[i..].trim_start();
        let mut value = String::new();
        if let Some(v) = after.strip_prefix('=') {
            let v = v.trim_start();
            let (text, used) = match v.chars().next()? {
                q @ ('"' | '\'') => {
                    let end = v[1..].find(q)?;
                    (&v[1..1 + end], end + 2)
                }
                _ => {
                    let end = v.find(|c: char| c.is_whitespace() || c == '>')?;
                    (&v[..end], end)
                }
            };
            value = unescape(text).into_owned();
            i = s.len() - v.len() + used;
        }
        attrs.push((key, value));
    }
}

/// `&amp;` and the like.
fn unescape(s: &str) -> Cow<'_, str> {
    const NAMED: [(&str, &str); 24] = [
        ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", "\u{a0}"), ("copy", "©"), ("reg", "®"),
        ("mdash", "—"), ("ndash", "–"), ("hellip", "…"), ("rarr", "→"), ("larr", "←"), ("uarr", "↑"), ("darr", "↓"), ("times", "×"),
        ("deg", "°"), ("bull", "•"), ("middot", "·"), ("euro", "€"), ("laquo", "«"), ("raquo", "»"), ("check", "✓"), ("plusmn", "±"),
    ];
    if !s.contains('&') {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let found = rest.find(';').filter(|&e| e < 12).and_then(|e| {
            let name = &rest[1..e];
            let c = match name.strip_prefix('#') {
                Some(n) => {
                    let code = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                    code.and_then(char::from_u32)?.to_string()
                }
                None => NAMED.iter().find(|(n, _)| *n == name)?.1.to_string(),
            };
            Some((c, e + 1))
        });
        let (c, used) = found.unwrap_or(("&".into(), 1));
        out.push_str(&c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tag(kids)` for an element, the text itself for text.
    fn show(n: &Node) -> String {
        if n.tag.is_empty() {
            return n.text.clone();
        }
        let kids = n.kids.iter().map(show).filter(|k| !k.is_empty() && k.trim_matches('\n') != "");
        format!("{}({})", n.tag, kids.collect::<Vec<_>>().join("|"))
    }

    #[test]
    fn html_and_markdown_share_one_tree() {
        let d = read("<div class=\"card big\" id=x>\n\n**Bold** <span style='color:red'>red</span>\n\n</div>\n\nafter", true);
        assert_eq!(show(&d.root), "body(div(p(strong(Bold)| |span(red)))|p(after))");
        let card = &d.root.kids[0];
        assert_eq!((card.attr("class"), card.attr("id")), (Some("card big"), Some("x")));
        assert!(d.runs);
    }

    #[test]
    fn styles_are_collected_and_scripts_dropped() {
        let text = "<style>\nh1 { color: red }\n\n.a > b {}\n</style>\n\n<script>if (a < b) x()</script>\n\nText";
        let d = read(text, true);
        assert_eq!(show(&d.root).replace('\n', ""), "body(p(Text))");
        assert_eq!(d.css.trim(), "h1 { color: red }\n\n.a > b {}");
        assert!(show(&read(text, false).root).contains("pre()"), "the code is shown instead");
    }

    #[test]
    fn snippets_give_their_result_or_their_code() {
        let text = "```css\nb { color: red }\n```\n\n```html\n<html><head><title>T</title><style>i {}</style></head><body class=\"q\"></div><b>x</b></body></html>\n```\n\n```rust\nfn\n```\n";
        let d = read(text, true);
        assert_eq!(show(&d.root).replace('\n', ""), "body(snippet(body(b(x)))|pre())");
        assert_eq!((d.css.as_str(), d.snippet_css.as_str()), ("", "i {}b { color: red }\n"));
        assert_eq!(d.root.kids[0].kids[0].attr("class"), Some("q"));
        assert_eq!(show(&read(text, false).root), "body(pre()|pre()|pre())");
        assert_eq!(read("```css\nb {}\n```\n\n*x*", true).css, "b {}\n", "no HTML snippet: the document's");
        assert!(!read("```rust\nfn\n```\n<br>\n", true).runs);
    }

    #[test]
    fn broken_html_does_not_stop_it() {
        for text in ["<div", "<div class=", "<div class=\"a", "</div></p></body>", "<", "<é>", "< b", "<b><i>x</b></i>", "<ul><li>a<li>b</ul>", "a &amp &#x41; &#99999999; &nope;", "<style>", "<svg><path d='M0'/><text>no</text></svg>", "```html\n</div><\n```"] {
            for run in [true, false] {
                read(text, run);
            }
        }
        assert_eq!(show(&read("<ul><li>a<li>b</ul>", true).root), "body(ul(li(a)|li(b)))");
        assert_eq!(unescape("a &amp; b &#x41;&#66; & &nope;"), "a & b AB & &nope;");
    }
}
