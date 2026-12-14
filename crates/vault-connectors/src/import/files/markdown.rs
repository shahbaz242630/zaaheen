//! An instruction file (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`) turned into
//! lines (ADR-126 D-4). Only prose and list items become lines; code,
//! comments, tables, pictures, rules, tags, `@imports` and headings go.

use super::super::flags::clean_hidden;
use super::inline::{clean_inline, is_heading, list_item, quote_body};
use super::raw::RawLine;
use super::{finish_line, raw_lines, MAX_LINES, PREFIX};

/// Turn an instruction file into lines, each starting with
/// [`PREFIX`] (`How the user wants AI apps to work: `), in file order.
/// Reading stops past [`MAX_LINES`] lines: such a file cannot be imported
/// whole, so the rest is not worth the time.
#[must_use]
pub fn instruction_lines(markdown: &str) -> Vec<String> {
    let lines = raw_lines(markdown);
    let body = skip_front_matter(&lines);
    let mut b = Builder::default();
    let mut fence: Option<(char, usize)> = None;
    let mut in_comment = false;
    let mut in_code = false;
    let mut in_table = false;
    for raw in body {
        if b.out.len() > MAX_LINES {
            break; // too many to import whole: the render leaves it out
        }
        // An HTML comment (it may span lines) is removed first, outside code.
        let mut line = raw.clone();
        if fence.is_none() {
            let (kept, still_open) = comment_free(line.clean(), in_comment);
            if in_comment && still_open {
                continue;
            }
            in_comment = still_open;
            let kept_blank = kept
                .iter()
                .all(|(a, b)| line.clean()[*a..*b].trim().is_empty());
            if kept_blank && !line.clean().trim().is_empty() {
                continue; // a comment-only line is not a paragraph break
            }
            if kept != [(0, line.clean().len())] {
                line = line.select(&kept);
            }
        }
        let (quoted, text) = quote_body(line.clean());
        let trimmed = text.trim();
        let indent = indent_of(text);

        if let Some((ch, len)) = fence {
            if closes_fence(trimmed, ch, len) {
                fence = None;
            }
            continue;
        }
        if in_code && (trimmed.is_empty() || (indent >= 4 && !quoted)) {
            continue;
        }
        in_code = false;
        if let Some(open) = opens_fence(trimmed) {
            b.flush();
            fence = Some(open);
            continue;
        }
        if trimmed.is_empty() {
            b.blank();
            in_table = false;
            continue;
        }
        if indent >= 4 && !quoted && b.prev_blank && !b.in_list && b.para.is_empty() {
            in_code = true;
            continue;
        }
        if is_heading(trimmed) {
            b.flush();
            b.reset_context();
            continue;
        }
        if is_setext(trimmed, '=') && !b.para.is_empty() {
            b.para.clear();
            b.reset_context();
            continue;
        }
        if is_setext(trimmed, '-') && !b.para.is_empty() && !b.para_in_list {
            b.para.clear();
            b.reset_context();
            continue;
        }
        if is_rule(trimmed) {
            b.flush();
            b.reset_context();
            continue;
        }
        if is_table_delimiter(trimmed) {
            if b.para.last().is_some_and(|l| l.contains('|')) {
                b.para.pop(); // the header row
            }
            in_table = true;
            continue;
        }
        if trimmed.starts_with('|') || (in_table && trimmed.contains('|')) {
            in_table = true;
            continue;
        }
        if let Some(item) = list_item(trimmed) {
            b.flush();
            b.in_list = true;
            b.prev_blank = false;
            if is_junk(item) {
                continue;
            }
            b.item_leads.retain(|(i, _)| *i < indent);
            b.item = Some((indent, line.raw_of(item)));
            continue;
        }
        if is_junk(trimmed) {
            continue;
        }
        if b.item.is_some() && !b.prev_blank {
            // A soft-wrapped list item.
            if let Some((_, t)) = b.item.as_mut() {
                t.push(' ');
                t.push_str(&line.raw_of(trimmed));
            }
            continue;
        }
        if b.prev_blank || b.item.is_some() {
            b.flush();
        }
        if b.in_list && b.prev_blank && indent < 2 && !quoted {
            // A paragraph after the list ends it.
            b.in_list = false;
            b.item_leads.clear();
        }
        if b.para.is_empty() {
            b.para_in_list = b.in_list;
        }
        b.para.push(line.raw_of(trimmed));
        b.prev_blank = false;
    }
    b.flush();
    b.out
}

/// The lines after a leading `---` ... `---` (or `...`) block. Without a
/// closing line there is no front matter.
pub(super) fn skip_front_matter(lines: &[RawLine]) -> &[RawLine] {
    if lines.first().map(|l| l.clean().trim()) != Some("---") {
        return lines;
    }
    match lines[1..]
        .iter()
        .position(|l| matches!(l.clean().trim(), "---" | "..."))
    {
        Some(end) => &lines[end + 2..],
        None => lines,
    }
}

/// The lines of the front matter (without the `---` lines), if any.
pub(super) fn front_matter(lines: &[RawLine]) -> Option<&[RawLine]> {
    if lines.first().map(|l| l.clean().trim()) != Some("---") {
        return None;
    }
    let end = lines[1..]
        .iter()
        .position(|l| matches!(l.clean().trim(), "---" | "..."))?;
    Some(&lines[1..=end])
}

#[derive(Default)]
struct Builder {
    out: Vec<String>,
    /// The paragraph being read (soft-wrapped lines). Texts here are raw:
    /// hidden characters kept for the paste reader's flag; decisions read
    /// them through [`ends_with_colon`].
    para: Vec<String>,
    /// The paragraph started inside a list (it continues an item).
    para_in_list: bool,
    /// The list item being read: indent and text.
    item: Option<(usize, String)>,
    /// A paragraph ending in `:` that leads the list after it.
    lead: Option<String>,
    /// List items ending in `:` that lead the items nested under them.
    item_leads: Vec<(usize, String)>,
    prev_blank: bool,
    in_list: bool,
}

impl Builder {
    fn blank(&mut self) {
        self.flush();
        self.prev_blank = true;
    }

    /// A heading, a rule or a setext heading ends every lead-in.
    fn reset_context(&mut self) {
        self.lead = None;
        self.item_leads.clear();
        self.in_list = false;
        self.prev_blank = true;
    }

    fn flush(&mut self) {
        if let Some((indent, text)) = self.item.take() {
            let text = clean_inline(&text);
            if ends_with_colon(&text) {
                self.item_leads.push((indent, text));
            } else {
                let mut parts: Vec<&str> = Vec::new();
                if let Some(l) = &self.lead {
                    parts.push(l);
                }
                parts.extend(self.item_leads.iter().map(|(_, t)| t.as_str()));
                parts.push(&text);
                self.emit(&parts.join(" "));
            }
        }
        if !self.para.is_empty() {
            let text = clean_inline(&self.para.join(" "));
            self.para.clear();
            if self.para_in_list {
                // A further paragraph of a list item keeps the list's lead.
                self.emit(&text);
            } else if ends_with_colon(&text) {
                self.lead = Some(text);
                self.item_leads.clear();
            } else {
                self.lead = None;
                self.item_leads.clear();
                self.emit(&text);
            }
        }
    }

    fn emit(&mut self, text: &str) {
        if let Some(line) = finish_line(&format!("{PREFIX}{text}")) {
            self.out.push(line);
        }
    }
}

/// Columns of leading indentation (a tab counts 4).
fn indent_of(s: &str) -> usize {
    let mut n = 0;
    for c in s.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// The fence a line opens: its character and length (3 or more).
fn opens_fence(t: &str) -> Option<(char, usize)> {
    let ch = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = t.chars().take_while(|c| *c == ch).count();
    (len >= 3).then_some((ch, len))
}

/// A closing fence: the same character, at least as long, nothing after.
fn closes_fence(t: &str, ch: char, len: usize) -> bool {
    let run = t.chars().take_while(|c| *c == ch).count();
    run >= len && t.chars().skip(run).all(char::is_whitespace)
}

/// `true` when the text, as the user sees it, ends with `:` (a lead-in).
fn ends_with_colon(text: &str) -> bool {
    clean_hidden(text).0.trim_end().ends_with(':')
}

/// The byte ranges of `line` outside `<!-- ... -->`, and whether a comment
/// is still open at the end of the line.
fn comment_free(line: &str, mut open: bool) -> (Vec<(usize, usize)>, bool) {
    let mut kept = Vec::new();
    let mut at = 0;
    loop {
        let rest = &line[at..];
        if open {
            match rest.find("-->") {
                Some(end) => {
                    at += end + 3;
                    open = false;
                }
                None => return (kept, true),
            }
        } else {
            match rest.find("<!--") {
                Some(start) => {
                    kept.push((at, at + start));
                    at += start + 4;
                    open = true;
                }
                None => {
                    kept.push((at, line.len()));
                    return (kept, false);
                }
            }
        }
    }
}

/// `===` or `---` (two or more) under a paragraph: a setext heading.
fn is_setext(t: &str, ch: char) -> bool {
    t.chars().filter(|c| *c == ch).count() >= 2 && t.chars().all(|c| c == ch || c == ' ')
}

/// A thematic break: three or more `-`, `*` or `_`, spaces allowed.
fn is_rule(t: &str) -> bool {
    ['-', '*', '_'].iter().any(|ch| {
        t.chars().filter(|c| c == ch).count() >= 3 && t.chars().all(|c| c == *ch || c == ' ')
    })
}

/// `|---|:--:|` or `--- | ---`: the row under a table header.
fn is_table_delimiter(t: &str) -> bool {
    t.contains('|') && t.contains('-') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// A line that carries no statement: only links, pictures, badges, tags,
/// an `@import`, hashtags, or no letters or digits at all.
fn is_junk(t: &str) -> bool {
    let t = t.trim();
    if t.starts_with('@') && !t.contains(char::is_whitespace) {
        return true; // `@~/.claude/rules.md`
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if !words.is_empty()
        && words
            .iter()
            .all(|w| w.starts_with('#') && w.len() > 1 && !w[1..].starts_with('#'))
    {
        return true; // `#rust #cli`
    }
    if is_tags_only(t) {
        return true; // `<rules>`, `</rules>`, `<br/>`
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        return !t.contains(char::is_whitespace);
    }
    let cleaned = clean_inline(t);
    let linkless = remove_link_spans(t);
    !cleaned.chars().any(char::is_alphanumeric) || !linkless.chars().any(char::is_alphanumeric)
}

/// Only `<tag ...>`, `</tag>` or `<tag/>` pieces, with spaces between.
fn is_tags_only(t: &str) -> bool {
    let mut rest = t.trim();
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let Some(inner) = rest.strip_prefix('<') else {
            return false;
        };
        let Some(end) = inner.find('>') else {
            return false;
        };
        let tag = inner[..end].trim_start_matches('/');
        let first = tag.chars().next();
        if !first.is_some_and(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        rest = inner[end + 1..].trim_start();
    }
    true
}

/// The text with every `[..](..)`, `![..](..)`, `<http..>` and bare URL
/// removed (to tell a link-only line).
fn remove_link_spans(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        match link_end(&rest[open..]) {
            Some(len) => rest = &rest[open + len..],
            None => {
                out.push('[');
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace()
        .filter(|w| {
            !(w.starts_with("http://")
                || w.starts_with("https://")
                || w.starts_with("<http")
                || *w == "!")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Longest link looked for, in bytes: a scan per `[` must stay short, or a
/// line of brackets would take quadratic time.
const MAX_LINK_BYTES: usize = 512;

/// Length of `[text](url)` (nested brackets allowed, for badges) at the
/// start of `s`, at most [`MAX_LINK_BYTES`] long.
pub(super) fn link_end(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut close = None;
    for (i, c) in s.char_indices().take_while(|(i, _)| *i < MAX_LINK_BYTES) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let after = &s[close + 1..];
    let url = after.strip_prefix('(')?;
    let end = url
        .char_indices()
        .take_while(|(i, _)| close + 2 + i < MAX_LINK_BYTES)
        .find(|(_, c)| *c == ')')?
        .0;
    Some(close + 2 + end + 1)
}
