//! Files of AI coding tools turned into import lines (ADR-126 D-4; import
//! step 2, `notes/import-feature/IMPORT-STEP2-DESIGN.md`).
//!
//! Pure: no file I/O (the desktop reads the files, ADR-SEC-059), no model.
//! The rendered text goes through the step-1 paste path unchanged
//! ([`crate::import::paste::parse`], then the keeper's check and save), so
//! every line is made safe for that parser here: one line break definition
//! shared with it ([`split_lines`]), structure read on the text with hidden
//! characters cleaned, no line that opens a code fence, and each line read
//! back as its cleaned text and undated (D-5). Lines keep their hidden
//! characters, so the review flags them (Rules File Backdoor).

mod inline;
mod markdown;
mod memory;
mod raw;

use chrono::NaiveDate;
use serde::Serialize;

use super::flags::{clean_hidden, flag_view, is_secret_like, trim_line_ends};
use super::paste::{is_fence_line, parse_line, split_lines, LINE_BREAKS};
use super::{MAX_LINES, MAX_PASTE_BYTES};

pub use markdown::instruction_lines;
pub use memory::{auto_memory_line, AutoMemory};

/// The start of every line that says how the user wants AI apps to work
/// (a `feedback` note, every instruction-file line).
pub const PREFIX: &str = "How the user wants AI apps to work: ";

/// A file with this many secret-like lines or more is left out whole: it is
/// a configuration dump, not notes about the user (ADR-SEC-059 item 7).
pub const SECRET_LINES_LEAVE_OUT: usize = 3;

/// Longest file name shown in a notice, in characters.
pub const MAX_NAME_CHARS: usize = 80;

/// What a file is. The order is the render order (D-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// A user-level instruction file (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`).
    Instructions,
    /// A Claude Code auto-memory note.
    AutoMemory,
}

/// One file the desktop read, ready to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// What it is.
    pub kind: FileKind,
    /// The tool for an instruction file, the project for a note: files are
    /// taken in kind, then group, then name order.
    pub group: String,
    /// The name shown if the file is left out (relative, never a full path).
    pub name: String,
    /// The decoded text.
    pub text: String,
}

/// Why a note or a line gave nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// A `type: project` note (about the work, not the user).
    ProjectNote,
    /// A `type: reference` note.
    ReferenceNote,
    /// No `type`, or one we do not read.
    NoType,
    /// Nothing to say once cleaned.
    Empty,
    /// The paste reader would not read it back exactly as written (it
    /// would take a date, a list mark or a code fence from it).
    WouldChange,
}

/// Why a whole file was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOutReason {
    /// It would take the import past its size or line limit.
    OverLimit,
    /// It holds [`SECRET_LINES_LEAVE_OUT`] or more secret-like lines.
    SecretLike,
}

/// A file left out whole, named for the notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    /// The file's name, cleaned and at most [`MAX_NAME_CHARS`] characters.
    pub name: String,
    /// Why.
    pub reason: LeftOutReason,
}

/// How many notes were skipped for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkipCount {
    /// The reason.
    pub reason: SkipReason,
    /// How many.
    pub count: usize,
}

/// The import text and what did not make it in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rendered {
    /// One line per fact, joined with `\n`; within [`MAX_PASTE_BYTES`] and
    /// [`MAX_LINES`].
    pub text: String,
    /// Lines in `text`.
    pub lines: usize,
    /// Files that gave at least one line.
    pub files_used: usize,
    /// Notes skipped, counted by reason (reason order).
    pub skipped: Vec<SkipCount>,
    /// Files left out whole, in render order.
    pub left_out: Vec<LeftOut>,
}

/// Render many files into one import text, in the fixed order (instruction
/// files, then notes by project, then by file name). A file that would
/// cross [`MAX_PASTE_BYTES`] or [`MAX_LINES`] (counted after prefixes), or
/// that holds [`SECRET_LINES_LEAVE_OUT`] secret-like lines, is left out
/// whole and named; later files that fit are still taken.
#[must_use]
pub fn render(files: &[SourceFile]) -> Rendered {
    render_within(files, MAX_PASTE_BYTES, MAX_LINES)
}

/// [`render`] with the limits given (tests use small ones).
fn render_within(files: &[SourceFile], max_bytes: usize, max_lines: usize) -> Rendered {
    let mut order: Vec<&SourceFile> = files.iter().collect();
    order.sort_by(|a, b| (a.kind, &a.group, &a.name).cmp(&(b.kind, &b.group, &b.name)));

    let mut text = String::new();
    let mut lines = 0usize;
    let mut files_used = 0usize;
    let mut skipped: Vec<SkipCount> = Vec::new();
    let mut left_out = Vec::new();
    for file in order {
        let file_lines = match file.kind {
            FileKind::Instructions => instruction_lines(&file.text),
            FileKind::AutoMemory => match auto_memory_line(&file.text) {
                AutoMemory::Line(l) => vec![l],
                AutoMemory::Skipped(reason) => {
                    match skipped.iter_mut().find(|s| s.reason == reason) {
                        Some(s) => s.count += 1,
                        None => skipped.push(SkipCount { reason, count: 1 }),
                    }
                    continue;
                }
            },
        };
        if file_lines.is_empty() {
            continue;
        }
        let secrets = file_lines
            .iter()
            .filter(|l| is_secret_like(&flag_view(l)))
            .count();
        let reason = if secrets >= SECRET_LINES_LEAVE_OUT {
            Some(LeftOutReason::SecretLike)
        } else {
            let added: usize = file_lines.iter().map(|l| l.len() + 1).sum();
            // Every line but the very first has a `\n` before it.
            let bytes = text.len() + added - usize::from(text.is_empty());
            (bytes > max_bytes || lines + file_lines.len() > max_lines)
                .then_some(LeftOutReason::OverLimit)
        };
        if let Some(reason) = reason {
            left_out.push(LeftOut {
                name: display_name(&file.name),
                reason,
            });
            continue;
        }
        for l in &file_lines {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(l);
        }
        lines += file_lines.len();
        files_used += 1;
    }
    skipped.sort_by_key(|s| s.reason);
    Rendered {
        text,
        lines,
        files_used,
        skipped,
        left_out,
    }
}

/// A file name safe to show: hidden characters and line breaks gone, at
/// most [`MAX_NAME_CHARS`] characters.
#[must_use]
pub fn display_name(name: &str) -> String {
    let flat: String = name
        .chars()
        .map(|c| if LINE_BREAKS.contains(&c) { ' ' } else { c })
        .collect();
    let (clean, _) = clean_hidden(&flat);
    clean.trim().chars().take(MAX_NAME_CHARS).collect()
}

/// Every line of a file, split on the paste parser's own line breaks.
fn raw_lines(text: &str) -> Vec<raw::RawLine> {
    split_lines(text)
        .into_iter()
        .map(raw::RawLine::new)
        .collect()
}

/// The text the paste reader shows for `line`: hidden characters and
/// edge marks gone, as its own line reader does.
fn seen_text(line: &str) -> String {
    clean_hidden(trim_line_ends(line)).0.trim().to_string()
}

/// The finished form of a line, or `None` when the paste reader would not
/// read it back as written and undated. The line keeps its hidden
/// characters (the reader flags them for the user, ADR-SEC-058); it must
/// hold no line break, open no code fence, and read back as exactly its
/// cleaned text (no list mark or date taken from it).
fn finish_line(line: &str) -> Option<String> {
    let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
    // A leading byte-order mark (a file's encoding mark) goes: on the first
    // line of the text the paste reader would drop it unflagged anyway.
    let t = trim_line_ends(trim_line_ends(&collapsed).trim_start_matches('\u{FEFF}'));
    let seen = seen_text(t);
    if !seen.chars().any(char::is_alphanumeric)
        || t.contains(LINE_BREAKS)
        || is_fence_line(t)
        || is_fence_line(&seen)
    {
        return None;
    }
    let read = parse_line(1, t, NaiveDate::MAX)?;
    (read.text == seen && read.date.is_none()).then(|| t.to_string())
}

#[cfg(test)]
mod tests;
