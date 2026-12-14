//! Reading the files of AI coding tools from the user's home (ADR-126 D-3,
//! ADR-SEC-059 items 2-5).
//!
//! Only fixed paths, resolved here: `<claude>/CLAUDE.md`, `~/.codex/AGENTS.md`,
//! `~/.gemini/GEMINI.md`, and `<claude>/projects/*/memory/*.md` except the
//! `MEMORY.md` index, where `<claude>` is `CLAUDE_CONFIG_DIR` if set, else
//! `~/.claude`. Nothing else is opened (a name that is not one of these is
//! never even looked at), nothing is run, no link is followed.
//!
//! Every entry: `symlink_metadata`, links refused (on Windows: symlinks and
//! junctions), online-only cloud entries refused before they are touched,
//! regular files only, the canonical path inside the canonical tool folder,
//! opened without following a link and without waiting on a FIFO, the open
//! handle re-checked, read bounded. Logs carry counts and reason codes only:
//! never a path, a name or a line (ADR-SEC-059 item 8).

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tracing::instrument;
use vault_app::import::files::{FileKind, SourceFile};
use vault_app::location::pointer::is_plain_local;

use super::checks;
pub use super::codes::{LeftOutWhy, Refused, Tool};
use super::safe::{check_dir, check_file, open_no_follow, same_regular_file};

/// How much the reader may do (ADR-SEC-059 item 4; D-3).
#[derive(Clone, Debug)]
pub struct Limits {
    /// Largest file read, in bytes.
    pub file_bytes: u64,
    /// Bytes read in all.
    pub total_bytes: u64,
    /// Claude Code project folders looked into.
    pub projects: usize,
    /// Notes taken from one project.
    pub notes_per_project: usize,
    /// Notes taken in all.
    pub notes: usize,
    /// Entries listed from one folder.
    pub entries_per_dir: usize,
    /// Time for the whole read.
    pub budget: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 256 * 1024,
            total_bytes: 2 * 1024 * 1024,
            projects: 200,
            notes_per_project: 100,
            notes: 2_000,
            entries_per_dir: 200,
            budget: Duration::from_secs(15),
        }
    }
}

/// Where the tools keep their files: the user's home, and Claude Code's own
/// override of its folder.
#[derive(Clone, Debug)]
pub struct Places {
    /// The user's home folder.
    pub home: PathBuf,
    /// `CLAUDE_CONFIG_DIR`, when set.
    pub claude_config_dir: Option<PathBuf>,
}

impl Places {
    /// From this process's environment: `USERPROFILE` on Windows (what
    /// Node's `os.homedir()` reads there, so where the tools write), `HOME`
    /// elsewhere. `None` without a home.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let var = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        #[cfg(windows)]
        let home = var("USERPROFILE")?;
        #[cfg(not(windows))]
        let home = var("HOME")?;
        Some(Self {
            home,
            claude_config_dir: var("CLAUDE_CONFIG_DIR"),
        })
    }
}

/// What the reader collected.
#[derive(Debug, Default)]
pub struct Collected {
    /// Every file read and decoded.
    pub files: Vec<SourceFile>,
    /// Files read per tool.
    pub found: BTreeMap<Tool, usize>,
    /// Claude Code projects that gave at least one note.
    pub projects: usize,
    /// Entries not read, by reason.
    pub refused: BTreeMap<Refused, usize>,
    /// Files left out, with their relative names (not yet cleaned).
    pub left_out: Vec<(String, LeftOutWhy)>,
}

/// Read every coding-tool file `places` holds, within `limits`. Never
/// fails: whatever cannot be read is counted or named.
#[instrument(skip_all)]
pub fn collect(places: &Places, limits: &Limits) -> Collected {
    let mut walk = Walk {
        limits,
        // An impossible budget ends the read at once rather than panicking.
        deadline: Instant::now()
            .checked_add(limits.budget)
            .unwrap_or_else(Instant::now),
        timed_out: false,
        bytes: 0,
        notes: 0,
        // Claude Code's name for the home folder (no trailing separator),
        // dropped from project names so the account name never shows.
        encoded_home: checks::encode_path(&places.home.to_string_lossy())
            .trim_end_matches('-')
            .to_string(),
        out: Collected::default(),
    };
    let claude = places
        .claude_config_dir
        .clone()
        .unwrap_or_else(|| places.home.join(".claude"));
    let codex = places.home.join(".codex");
    let gemini = places.home.join(".gemini");
    let claude_root = if places.claude_config_dir.is_some() {
        walk.config_root(&claude, &places.home)
    } else {
        walk.root(&claude)
    };
    let codex_root = walk.root(&codex);
    let gemini_root = walk.root(&gemini);
    let instruction_files = [
        (
            Tool::ClaudeCodeInstructions,
            &claude,
            &claude_root,
            "CLAUDE.md",
            "claude_code",
        ),
        (
            Tool::CodexInstructions,
            &codex,
            &codex_root,
            "AGENTS.md",
            "codex",
        ),
        (
            Tool::GeminiInstructions,
            &gemini,
            &gemini_root,
            "GEMINI.md",
            "gemini",
        ),
    ];
    for (tool, folder, root, file_name, group) in instruction_files {
        let Some(root) = root else {
            continue;
        };
        let target = folder.join(file_name);
        if walk.read_file(root, &target, FileKind::Instructions, group, file_name) {
            *walk.out.found.entry(tool).or_default() += 1;
        }
    }
    if let Some(root) = claude_root {
        walk.notes(&root, &claude.join("projects"));
    }
    let out = walk.out;
    let note_folders = out.projects;
    tracing::info!(
        notes_read = out.found.get(&Tool::ClaudeCodeNotes).copied().unwrap_or(0),
        note_folders_read = note_folders,
        instructions_read = out
            .found
            .iter()
            .filter(|(t, _)| **t != Tool::ClaudeCodeNotes)
            .map(|(_, n)| n)
            .sum::<usize>(),
        refused_count = out.refused.values().sum::<usize>(),
        left_out_count = out.left_out.len(),
        "coding tool files read"
    );
    out
}

/// One read in progress.
struct Walk<'a> {
    limits: &'a Limits,
    deadline: Instant,
    timed_out: bool,
    /// Bytes read so far.
    bytes: u64,
    /// Notes attempted so far (against [`Limits::notes`]).
    notes: usize,
    /// The home folder as Claude Code encodes it ([`checks::encode_path`]).
    encoded_home: String,
    out: Collected,
}

impl Walk<'_> {
    fn refuse(&mut self, reason: Refused) {
        tracing::debug!(reason = reason.code(), "coding tool entry not read");
        *self.out.refused.entry(reason).or_default() += 1;
    }

    fn leave_out(&mut self, name: &str, why: LeftOutWhy) {
        tracing::debug!(reason = why.code(), "coding tool file left out");
        self.out.left_out.push((name.to_string(), why));
    }

    /// Whether the time ran out (counted once).
    fn out_of_time(&mut self) -> bool {
        if !self.timed_out && Instant::now() >= self.deadline {
            self.timed_out = true;
            self.refuse(Refused::TimeLimit);
        }
        self.timed_out
    }

    /// A tool's folder, canonical, when it is there and may be read.
    #[instrument(skip_all)]
    fn root(&mut self, folder: &Path) -> Option<PathBuf> {
        if !is_plain_local(folder) {
            self.refuse(Refused::NotLocal);
            return None;
        }
        self.dir_ok(folder)?;
        let Ok(canonical) = fs::canonicalize(folder) else {
            self.refuse(Refused::Unreadable);
            return None;
        };
        if !is_plain_local(&canonical) {
            self.refuse(Refused::Network);
            return None;
        }
        Some(canonical)
    }

    /// The folder `CLAUDE_CONFIG_DIR` names, canonical, when it is a tool
    /// folder and not one that would let the reader roam: never a drive's
    /// top level or the home folder itself, and on Unix owned by the home
    /// folder's owner and writable by nobody else.
    #[instrument(skip_all)]
    fn config_root(&mut self, folder: &Path, home: &Path) -> Option<PathBuf> {
        let canonical = self.root(folder)?;
        let home = fs::canonicalize(home).ok();
        if canonical.parent().is_none() || home.as_deref() == Some(canonical.as_path()) {
            self.refuse(Refused::UnsafeFolder);
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let owner = home.as_deref().and_then(|h| fs::metadata(h).ok());
            let safe = match (fs::metadata(&canonical), owner) {
                (Ok(dir), Some(owner)) => dir.uid() == owner.uid() && dir.mode() & 0o022 == 0,
                _ => false,
            };
            if !safe {
                self.refuse(Refused::UnsafeFolder);
                return None;
            }
        }
        Some(canonical)
    }

    /// `Some(())` when `folder` is a real local folder that may be listed:
    /// there, not a link, not online-only. Silent when it is not there.
    fn dir_ok(&mut self, folder: &Path) -> Option<()> {
        let meta = match fs::symlink_metadata(folder) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(_) => {
                self.refuse(Refused::Unreadable);
                return None;
            }
        };
        match check_dir(&meta) {
            Ok(()) => Some(()),
            Err(reason) => {
                self.refuse(reason);
                None
            }
        }
    }

    /// The entries of a checked folder, sorted by name, at most
    /// [`Limits::entries_per_dir`] of them. Up to ten times that many names
    /// are listed and sorted first, so which ones are kept does not depend
    /// on the order the disk lists them in (for any folder that size).
    #[instrument(skip_all)]
    fn list(&mut self, folder: &Path) -> Option<Vec<(String, PathBuf)>> {
        self.dir_ok(folder)?;
        let Ok(entries) = fs::read_dir(folder) else {
            self.refuse(Refused::Unreadable);
            return None;
        };
        let keep = self.limits.entries_per_dir;
        let scan = keep.saturating_mul(10);
        let mut out = Vec::new();
        let mut more = false;
        for entry in entries {
            if out.len() == scan {
                more = true;
                break;
            }
            match entry {
                Ok(e) => out.push((e.file_name().to_string_lossy().into_owned(), e.path())),
                Err(_) => self.refuse(Refused::Unreadable),
            }
        }
        out.sort();
        if more || out.len() > keep {
            out.truncate(keep);
            self.refuse(Refused::TooManyEntries);
        }
        Some(out)
    }

    /// Claude Code's notes: `projects/*/memory/*.md`, one level each.
    #[instrument(skip_all)]
    fn notes(&mut self, root: &Path, projects: &Path) {
        let Some(entries) = self.list(projects) else {
            return;
        };
        let mut looked_into = 0usize;
        for (folder_name, project) in entries {
            if self.out_of_time() {
                return;
            }
            let Ok(meta) = fs::symlink_metadata(&project) else {
                self.refuse(Refused::Unreadable);
                continue;
            };
            // A stray file in `projects` is not a project: passed over.
            if !meta.file_type().is_symlink() && !meta.is_dir() {
                continue;
            }
            if let Err(reason) = check_dir(&meta) {
                self.refuse(reason);
                continue;
            }
            if looked_into == self.limits.projects {
                self.refuse(Refused::LimitReached);
                continue;
            }
            looked_into += 1;
            let group = checks::project_name(&folder_name, &self.encoded_home);
            if self.project_notes(root, &project.join("memory"), &group) {
                self.out.projects += 1;
            }
        }
    }

    /// One project's notes; whether any was read.
    fn project_notes(&mut self, root: &Path, memory: &Path, group: &str) -> bool {
        let Some(entries) = self.list(memory) else {
            return false;
        };
        let mut taken = 0usize;
        let mut any = false;
        for (file_name, path) in entries {
            if !checks::is_note_name(&file_name) {
                continue;
            }
            if taken == self.limits.notes_per_project || self.notes == self.limits.notes {
                self.refuse(Refused::LimitReached);
                continue;
            }
            taken += 1;
            self.notes += 1;
            let shown = format!("{group}/{file_name}");
            if self.read_file(root, &path, FileKind::AutoMemory, group, &shown) {
                any = true;
                *self.out.found.entry(Tool::ClaudeCodeNotes).or_default() += 1;
            }
        }
        any
    }

    /// Read one file under every ADR-SEC-059 rule; whether it was taken.
    /// Silent when the file is not there.
    #[instrument(skip_all)]
    fn read_file(
        &mut self,
        root: &Path,
        target: &Path,
        kind: FileKind,
        group: &str,
        shown: &str,
    ) -> bool {
        if self.out_of_time() {
            return false;
        }
        let before = match fs::symlink_metadata(target) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return false,
            Err(_) => {
                self.refuse(Refused::Unreadable);
                return false;
            }
        };
        if let Err(reason) = check_file(&before) {
            self.refuse(reason);
            return false;
        }
        let cap = self.limits.file_bytes;
        if before.len() > cap {
            self.leave_out(shown, LeftOutWhy::TooLarge);
            return false;
        }
        if self.bytes.saturating_add(before.len()) > self.limits.total_bytes {
            self.leave_out(shown, LeftOutWhy::OverLimit);
            return false;
        }
        let Ok(canonical) = fs::canonicalize(target) else {
            self.refuse(Refused::Unreadable);
            return false;
        };
        if !checks::inside(root, &canonical) {
            self.refuse(Refused::Outside);
            return false;
        }
        let Ok(file) = open_no_follow(&canonical) else {
            self.refuse(Refused::Unreadable);
            return false;
        };
        let Ok(after) = file.metadata() else {
            self.refuse(Refused::Unreadable);
            return false;
        };
        if !same_regular_file(&before, &after) {
            self.refuse(Refused::Changed);
            return false;
        }
        let mut bytes = Vec::new();
        if file
            .take(cap.saturating_add(1))
            .read_to_end(&mut bytes)
            .is_err()
        {
            self.refuse(Refused::Unreadable);
            return false;
        }
        let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if read > cap {
            self.leave_out(shown, LeftOutWhy::TooLarge);
            return false;
        }
        if self.bytes.saturating_add(read) > self.limits.total_bytes {
            self.leave_out(shown, LeftOutWhy::OverLimit);
            return false;
        }
        self.bytes += read;
        let Some(text) = checks::decode(&bytes) else {
            self.leave_out(shown, LeftOutWhy::NotText);
            return false;
        };
        self.out.files.push(SourceFile {
            kind,
            group: group.to_string(),
            name: shown.to_string(),
            text,
        });
        true
    }
}
