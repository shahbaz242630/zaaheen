//! One Claude Code auto-memory note (`memory/*.md`) turned into one line
//! (ADR-126 D-3, D-4).

use serde::Serialize;

use super::inline::{clean_inline, is_heading, list_item};
use super::markdown::{front_matter, skip_front_matter};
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
    let mut text = first_paragraph(skip_front_matter(&lines));
    if !text.chars().any(char::is_alphanumeric) {
        text = clean_inline(meta.description.as_deref().unwrap_or(""));
    }
    if !text.chars().any(char::is_alphanumeric) {
        return AutoMemory::Skipped(SkipReason::Empty);
    }
    match finish_line(&format!("{prefix}{text}")) {
        Some(line) => AutoMemory::Line(line),
        None => AutoMemory::Skipped(SkipReason::WouldChange),
    }
}

/// The first paragraph of the body, soft wraps joined, inline marks gone.
fn first_paragraph(body: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in body {
        let t = line.trim();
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
        parts.push(list_item(t).unwrap_or(t).to_string());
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
fn read_front_matter(lines: &[String]) -> Meta {
    let mut top: Vec<(String, String)> = Vec::new();
    let mut nested: Vec<(String, String)> = Vec::new();
    let mut in_metadata = false;
    // Which list the last key went to, and its indent.
    let mut last: Option<(bool, usize)> = None;
    for line in lines {
        let indent = line.chars().take_while(|c| *c == ' ').count();
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let key_value = t.split_once(':').filter(|(k, _)| is_key(k));
        match (indent, key_value) {
            (0, Some((k, v))) => {
                in_metadata = k == "metadata" && v.trim().is_empty();
                top.push((k.to_string(), v.trim().to_string()));
                last = Some((false, 0));
            }
            (i, Some((k, v))) if in_metadata && last.map_or(true, |(n, d)| !n || i <= d) => {
                nested.push((k.to_string(), v.trim().to_string()));
                last = Some((true, i));
            }
            (i, _) if i > 0 => {
                // A continuation of the last value.
                let list = match last {
                    Some((true, _)) => nested.last_mut(),
                    Some((false, _)) => top.last_mut(),
                    None => None,
                };
                if let Some((_, v)) = list {
                    if !v.is_empty() {
                        v.push(' ');
                    }
                    v.push_str(t);
                }
            }
            _ => {}
        }
    }
    let get = |key: &str| {
        top.iter()
            .chain(nested.iter())
            .find(|(k, v)| k == key && !v.is_empty())
            .map(|(_, v)| unquote(v))
    };
    Meta {
        kind: get("type").map(|v| v.trim().to_lowercase()),
        description: get("description"),
    }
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
    v.to_string()
}
