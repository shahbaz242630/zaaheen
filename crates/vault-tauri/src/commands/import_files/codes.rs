//! The codes the coding-tools reader reports (ADR-126 D-7): what was found,
//! why an entry was not read, why a file was left out. The window shows
//! words for each; logs carry only these codes.

/// What was found, for the "found" list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tool {
    /// Claude Code's auto-memory notes.
    ClaudeCodeNotes,
    /// `CLAUDE.md`.
    ClaudeCodeInstructions,
    /// `AGENTS.md`.
    CodexInstructions,
    /// `GEMINI.md`.
    GeminiInstructions,
}

impl Tool {
    /// The stable code the window shows words for.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::ClaudeCodeNotes => "claude_code_notes",
            Self::ClaudeCodeInstructions => "claude_code_instructions",
            Self::CodexInstructions => "codex_instructions",
            Self::GeminiInstructions => "gemini_instructions",
        }
    }
}

/// Why an entry was not read (counted, not named).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Refused {
    /// The folder given is not an absolute local path.
    NotLocal,
    /// The folder is on another computer.
    Network,
    /// A link (on Windows: a symlink or a junction).
    Link,
    /// Online-only: reading it would download it.
    CloudOnly,
    /// Not a regular file (or folder, where one was expected).
    NotRegular,
    /// Its real place is outside the tool's folder.
    Outside,
    /// A file with more than one name (a hard link). Checked on Unix only:
    /// stable Rust gives no link count on Windows (ADR-SEC-059).
    #[cfg_attr(not(unix), allow(dead_code))]
    HardLink,
    /// A folder named by `CLAUDE_CONFIG_DIR` that is unsafe to read from: a
    /// drive's top level, the home folder itself, or (Unix) owned by someone
    /// else or writable by others.
    UnsafeFolder,
    /// It changed between the check and the open.
    Changed,
    /// It could not be read.
    Unreadable,
    /// A folder listed more entries than the reader looks at.
    TooManyEntries,
    /// Past the number of projects or notes the reader takes.
    LimitReached,
    /// The time for the whole read ran out.
    TimeLimit,
}

impl Refused {
    /// The stable code the window shows words for.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::NotLocal => "not_local",
            Self::Network => "network",
            Self::Link => "link",
            Self::CloudOnly => "cloud_only",
            Self::NotRegular => "not_regular",
            Self::Outside => "outside",
            Self::HardLink => "hard_link",
            Self::UnsafeFolder => "unsafe_folder",
            Self::Changed => "changed",
            Self::Unreadable => "unreadable",
            Self::TooManyEntries => "too_many_entries",
            Self::LimitReached => "limit_reached",
            Self::TimeLimit => "time_limit",
        }
    }
}

/// Why a file the user may care about was left out (named in the notice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftOutWhy {
    /// Larger than `Limits::file_bytes`.
    TooLarge,
    /// Not UTF-8 or UTF-16 text, or holds a NUL.
    NotText,
    /// Would take the read past `Limits::total_bytes`.
    OverLimit,
}

impl LeftOutWhy {
    /// The stable code the window shows words for.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::TooLarge => "too_large",
            Self::NotText => "not_text",
            Self::OverLimit => "over_limit",
        }
    }
}
