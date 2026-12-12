//! Line-level iCalendar helpers: unfolding, folding, text escaping, content lines and
//! splitting a file into top-level lines and component blocks. Nothing here panics.

/// Logical lines: CR, LF or CRLF separated, folded lines joined (a line starting with a
/// space or tab continues the previous one, minus that one character). Empty lines are
/// dropped and a leading byte-order mark is ignored. No returned line contains CR or LF
/// or starts with a space or tab, so writing one back with [`fold_line`] is lossless.
pub(crate) fn unfold(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out: Vec<String> = Vec::new();
    for phys in text.split(['\r', '\n']) {
        if phys.is_empty() {
            continue;
        }
        if let Some(rest) = phys.strip_prefix([' ', '\t']) {
            match out.last_mut() {
                Some(last) => last.push_str(rest),
                None => {
                    let rest = rest.trim_start_matches([' ', '\t']);
                    if !rest.is_empty() {
                        out.push(rest.to_string());
                    }
                }
            }
        } else {
            out.push(phys.to_string());
        }
    }
    out
}

/// `line` + CRLF, split into segments of at most 75 octets (continuations start with one
/// space, which counts), never inside a UTF-8 character.
pub fn fold_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + line.len() / 74 * 3 + 2);
    let mut seg = 0;
    for ch in line.chars() {
        let n = ch.len_utf8();
        if seg + n > 75 {
            out.push_str("\r\n ");
            seg = 1;
        }
        out.push(ch);
        seg += n;
    }
    out.push_str("\r\n");
    out
}

/// TEXT value escaping: `\` `;` `,` and line breaks (CRLF, CR or LF become `\n`).
pub fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\\n");
            }
            c => out.push(c),
        }
    }
    out
}

/// Inverse of [`escape_text`]; `\N` is a line break too, unknown escapes stay as they are.
pub fn unescape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(e @ ('\\' | ';' | ',')) => out.push(e),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// `NAME;PARAM=VALUE;…:value`. The name and parameter names are upper-cased; parameter
/// values lose surrounding quotes.
pub(crate) struct ContentLine<'a> {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: &'a str,
}

impl ContentLine<'_> {
    /// Upper-cased value of parameter `name`, if present.
    pub fn param(&self, name: &str) -> Option<String> {
        self.params.iter().find(|(n, _)| n == name).map(|(_, v)| v.to_ascii_uppercase())
    }
}

/// Split at `sep` characters that are not inside double quotes.
fn split_unquoted(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut from = 0;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == sep && !quoted {
            parts.push(&s[from..i]);
            from = i + c.len_utf8();
        }
    }
    parts.push(&s[from..]);
    parts
}

/// A content line, or `None` when the line is not one (no `:` outside quotes, bad name).
pub(crate) fn parse_line(line: &str) -> Option<ContentLine<'_>> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(i)
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = split_unquoted(head, ';').into_iter();
    let name = parts.next().unwrap_or("");
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let mut params = Vec::new();
    for p in parts {
        let (n, v) = p.split_once('=').unwrap_or((p, ""));
        let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
        params.push((n.trim().to_ascii_uppercase(), v.to_string()));
    }
    Some(ContentLine { name: name.to_ascii_uppercase(), params, value })
}

pub(crate) enum Marker {
    Begin(String),
    End(String),
}

/// `BEGIN:X` / `END:X` (X upper-cased and trimmed).
pub(crate) fn marker(line: &str) -> Option<Marker> {
    let cl = parse_line(line)?;
    let what = cl.value.trim().to_ascii_uppercase();
    match cl.name.as_str() {
        "BEGIN" => Some(Marker::Begin(what)),
        "END" => Some(Marker::End(what)),
        _ => None,
    }
}

/// A top-level piece of a file, `VCALENDAR` wrappers removed.
pub(crate) enum Piece {
    /// A property or garbage line outside any component.
    Line(String),
    /// An `END:` with no matching `BEGIN:` (carries nothing; dropped).
    StrayEnd(String),
    /// `BEGIN:name` … `END:name`, including those two lines. `complete` is false when
    /// inner `END` lines are missing, or when the file, a `VCALENDAR` line or the `BEGIN`
    /// of another top-level component came before its `END` (then `END:name` was added).
    Block { name: String, lines: Vec<String>, complete: bool },
}

/// Components that only ever appear directly inside `VCALENDAR`.
const TOP_LEVEL: [&str; 6] = ["VEVENT", "VTODO", "VJOURNAL", "VFREEBUSY", "VTIMEZONE", "VAVAILABILITY"];

/// Does the block contain a nested `BEGIN:` (after its own first line)?
pub(crate) fn has_nested(block: &[String]) -> bool {
    block.iter().skip(1).any(|l| matches!(marker(l), Some(Marker::Begin(_))))
}

pub(crate) fn pieces(lines: Vec<String>) -> Vec<Piece> {
    let mut out = Vec::new();
    // Open component names (innermost last) and the lines of the current block.
    let mut open: Vec<String> = Vec::new();
    let mut block: Vec<String> = Vec::new();
    let mut complete = true;

    fn close(out: &mut Vec<Piece>, open: &mut Vec<String>, block: &mut Vec<String>, complete: bool) {
        // Only the outer END is added: inner components stay unterminated, so reading
        // the written block again still sees damaged nesting and keeps it as it was.
        let name = open.first().cloned().unwrap_or_default();
        open.clear();
        block.push(format!("END:{name}"));
        out.push(Piece::Block { name, lines: std::mem::take(block), complete });
    }

    for line in lines {
        let mark = marker(&line);
        let wrapper = matches!(&mark, Some(Marker::Begin(n) | Marker::End(n)) if n == "VCALENDAR");
        // A top-level component never nests: its BEGIN means the open block lost its END.
        let top_begin = matches!(&mark, Some(Marker::Begin(n)) if TOP_LEVEL.contains(&n.as_str()));
        if !open.is_empty() && (wrapper || top_begin) {
            close(&mut out, &mut open, &mut block, false);
            complete = true;
        }
        if open.is_empty() {
            match mark {
                _ if wrapper => {}
                Some(Marker::Begin(n)) => {
                    open.push(n);
                    block.push(line);
                }
                Some(Marker::End(_)) => out.push(Piece::StrayEnd(line)),
                None => out.push(Piece::Line(line)),
            }
            continue;
        }
        match mark {
            Some(Marker::Begin(n)) => open.push(n),
            Some(Marker::End(n)) => {
                if let Some(at) = open.iter().rposition(|o| *o == n) {
                    if at + 1 != open.len() {
                        complete = false; // inner END lines are missing
                    }
                    open.truncate(at);
                }
            }
            None => {}
        }
        block.push(line);
        if open.is_empty() {
            let name = marker(&block[0]).map(|m| match m {
                Marker::Begin(n) | Marker::End(n) => n,
            });
            out.push(Piece::Block { name: name.unwrap_or_default(), lines: std::mem::take(&mut block), complete });
            complete = true;
        }
    }
    if !open.is_empty() {
        close(&mut out, &mut open, &mut block, false);
    }
    out
}

/// The properties directly inside a block (nested components skipped), parsed; `Err`
/// with the first line that is not a content line.
pub(crate) fn properties(block: &[String]) -> Result<Vec<ContentLine<'_>>, String> {
    let inner = block.get(1..block.len().saturating_sub(1)).unwrap_or(&[]);
    let mut nested: Vec<String> = Vec::new();
    let mut props = Vec::new();
    for line in inner {
        match marker(line) {
            Some(Marker::Begin(n)) => nested.push(n),
            Some(Marker::End(n)) => {
                if let Some(at) = nested.iter().rposition(|o| *o == n) {
                    nested.truncate(at);
                }
            }
            None if nested.is_empty() => props.push(parse_line(line).ok_or_else(|| "a line that is not a property".to_string())?),
            None => {}
        }
    }
    Ok(props)
}
