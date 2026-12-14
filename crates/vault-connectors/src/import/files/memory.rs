//! One Claude Code auto-memory note (`memory/*.md`) turned into one line
//! (ADR-126 D-3, D-4).

use serde::Serialize;

use super::super::flags::{clean_hidden, is_hidden, is_text_joiner};
use super::inline::{clean_inline, is_heading, list_item};
use super::markdown::{front_matter, skip_front_matter};
use super::raw::RawLine;
use super::{finish_line, raw_lines, SkipReason, PREFIX};

/// What a note gives: one line, or why it gives none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoMemory {
    /// The line to import.
    Line(String),
    /// Left out, and why (counted for the notice).
    Skipped(SkipReason),
}

/// Turn a note into one line. Front matter `type` (top level, or under
/// `metadata:`) decides: `user` gives the text as is, `feedback` gives
/// `How the user wants AI apps to work: <text>`, anything else is skipped.
/// The text is the body's first paragraph (up to a blank line or a
/// `**Why:**` / `**How to apply:**` line), else the front-matter
/// `description`.
#[must_use]
pub fn auto_memory_line(file_text: &str) -> AutoMemory {
    let lines = raw_lines(file_text);
    let meta = front_matter(&lines)
        .map(read_front_matter)
        .unwrap_or_default();
    let prefix = match meta.kind.as_deref() {
        Some("user") => "",
        Some("feedback") => PREFIX,
        Some("project") => return AutoMemory::Skipped(SkipReason::ProjectNote),
        Some("reference") => return AutoMemory::Skipped(SkipReason::ReferenceNote),
        _ => return AutoMemory::Skipped(SkipReason::NoType),
    };
    let says_something = |t: &str| clean_hidden(t).0.chars().any(char::is_alphanumeric);
    let mut text = first_paragraph(skip_front_matter(&lines));
    if !says_something(&text) {
        text = clean_inline(meta.description.as_deref().unwrap_or(""));
    }
    if !says_something(&text) {
        return AutoMemory::Skipped(SkipReason::Empty);
    }
    match finish_line(&format!("{prefix}{text}")) {
        Some(line) => AutoMemory::Line(line),
        None => AutoMemory::Skipped(SkipReason::WouldChange),
    }
}

/// The first paragraph of the body, soft wraps joined, inline marks gone
/// (raw text: hidden characters kept for the paste reader's flag).
fn first_paragraph(body: &[RawLine]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut took_item = false;
    for line in body {
        let t = line.clean().trim();
        if parts.is_empty() && (t.is_empty() || is_heading(t)) {
            continue;
        }
        if t.is_empty()
            || is_heading(t)
            || t.starts_with("**Why:**")
            || t.starts_with("**How to apply:**")
            || t.starts_with("```")
            || t.starts_with("~~~")
        {
            break;
        }
        match list_item(t) {
            Some(item) => {
                // One fact: the first list item (a lead-in ending in `:`
                // folds into it); a second item ends the paragraph.
                let lead_in = clean_hidden(&parts.join(" ")).0.trim_end().ends_with(':');
                if took_item || !(parts.is_empty() || lead_in) {
                    break;
                }
                took_item = true;
                parts.push(line.raw_of(item));
            }
            None => parts.push(line.raw_of(t)), // a soft wrap
        }
    }
    clean_inline(&parts.join(" "))
}

#[derive(Default)]
struct Meta {
    kind: Option<String>,
    description: Option<String>,
}

/// `type` and `description`, top level first, else under `metadata:`.
/// Enough YAML for these files: `key: value`, quoted values, block
/// scalars (`>`, `|`) and plain values continued on indented lines.
fn read_front_matter(lines: &[RawLine]) -> Meta {
    // (key, value as seen, value raw)
    let mut top: Vec<(String, String, String)> = Vec::new();
    let mut nested: Vec<(String, String, String)> = Vec::new();
    let mut in_metadata = false;
    // Which list the last key went to, and its indent.
    let mut last: Option<(bool, usize)> = None;
    for line in lines {
        let clean = line.clean();
        let indent = clean.chars().take_while(|c| *c == ' ').count();
        let t = clean.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let key_value = t.split_once(':').filter(|(k, _)| is_key(k));
        match (indent, key_value) {
            (0, Some((k, v))) => {
                let v = v.trim();
                in_metadata = k == "metadata" && v.is_empty();
                top.push((k.to_string(), v.to_string(), line.raw_of(v)));
                last = Some((false, 0));
            }
            (i, Some((k, v))) if in_metadata && last.map_or(true, |(n, d)| !n || i <= d) => {
                let v = v.trim();
                nested.push((k.to_string(), v.to_string(), line.raw_of(v)));
                last = Some((true, i));
            }
            (i, _) if i > 0 => {
                // A continuation of the last value.
                let list = match last {
                    Some((true, _)) => nested.last_mut(),
                    Some((false, _)) => top.last_mut(),
                    None => None,
                };
                if let Some((_, seen, raw)) = list {
                    if !seen.is_empty() {
                        seen.push(' ');
                        raw.push(' ');
                    }
                    seen.push_str(t);
                    raw.push_str(&line.raw_of(t));
                }
            }
            _ => {}
        }
    }
    let get = |key: &str| {
        top.iter()
            .chain(nested.iter())
            .find(|(k, seen, _)| k == key && !seen.is_empty())
    };
    Meta {
        kind: get("type").map(|(_, seen, _)| unquote(seen).trim().to_lowercase()),
        description: get("description").map(|(_, _, raw)| unquote_raw(raw)),
    }
}

/// [`unquote`] of a raw value: hidden characters at its edges stay at the
/// edges, so the quotes are still found and the flag still fires.
fn unquote_raw(v: &str) -> String {
    let edge = |c: char| c.is_whitespace() || is_hidden(c) || is_text_joiner(c);
    let core = v.trim_matches(edge);
    let start = v.len() - v.trim_start_matches(edge).len();
    let lead = &v[..start];
    let trail = &v[start + core.len()..];
    format!("{lead}{}{trail}", unquote(core))
}

fn is_key(k: &str) -> bool {
    !k.is_empty()
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A YAML scalar's text: quotes and escapes resolved, a block-scalar
/// indicator (`>`, `|-`) dropped.
fn unquote(v: &str) -> String {
    let v = v.trim();
    for indicator in [">-", ">+", "|-", "|+", ">", "|"] {
        if let Some(rest) = v.strip_prefix(indicator) {
            if rest.is_empty() || rest.starts_with(' ') {
                return rest.trim().to_string();
            }
        }
    }
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n' | 't') => out.push(' '),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    // A plain value ends at a comment (`type: feedback # why`).
    v.split(" #").next().unwrap_or(v).trim_end().to_string()
}
