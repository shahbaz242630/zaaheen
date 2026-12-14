//! Import step 2, slice 1: "Your AI coding tools" (ADR-126 D-3, D-7;
//! ADR-SEC-059; `notes/import-feature/IMPORT-STEP2-DESIGN.md`).
//!
//! `import_find_coding_tools` takes no argument: the window names no path
//! and no kind. Rust resolves the home folder, reads the fixed files
//! ([`reader`]) on a blocking thread under a time budget, renders them into
//! import lines (`vault_connectors::import::files`, through vault-app), and
//! returns the text with what was found, skipped and left out. Nothing is
//! saved here: the window sends the text through `import_check` and
//! `import_save` (source kind `coding_tools`), where the keeper checks it.
//! Gated like `add_memory`. Never returns a path; logs counts and codes only.

mod checks;
mod codes;
mod reader;
mod safe;

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tauri::State;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tracing::instrument;
use vault_app::import::files::{self, LeftOutReason, SkipReason};

use crate::guard::{Entitled, Entitlement};

pub use reader::{Limits, Places};

/// The stable code for a read that ran past its time.
const ERR_TIMEOUT: &str = "import_find_timeout";
/// The stable code for a second read while one is running.
pub const ERR_BUSY: &str = "import_find_busy";
/// The stable code for a read that stopped unexpectedly.
const ERR_FAILED: &str = "import_find_failed";
/// Extra time the command waits for the reader beyond its own budget.
const GRACE: Duration = Duration::from_secs(1);

/// What one tool gave.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundTool {
    /// `claude_code_notes`, `claude_code_instructions`,
    /// `codex_instructions` or `gemini_instructions`.
    pub tool: &'static str,
    /// Files read.
    pub count: usize,
    /// For the notes: the projects they came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub projects: Option<usize>,
}

/// How many notes or entries gave nothing, for one reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkippedCount {
    /// The reason code.
    pub reason: &'static str,
    /// How many.
    pub count: usize,
}

/// A file left out whole, named for the notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOutFile {
    /// Relative name, hidden characters cleaned, at most 80 characters.
    pub name: String,
    /// The reason code.
    pub reason: &'static str,
}

/// The answer of `import_find_coding_tools`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FindResult {
    /// The import text, one fact per line, ready for `import_check`.
    pub text: String,
    /// What was found, by tool.
    pub found: Vec<FoundTool>,
    /// What gave nothing, by reason.
    pub skipped: Vec<SkippedCount>,
    /// Files left out whole.
    pub left_out: Vec<LeftOutFile>,
}

/// Read, render and summarise (synchronous; the command runs it on a
/// blocking thread).
#[must_use]
#[instrument(skip_all)]
pub fn find(places: &Places, limits: &Limits) -> FindResult {
    let collected = reader::collect(places, limits);
    let rendered = files::render(&collected.files);

    let found = collected
        .found
        .iter()
        .map(|(tool, count)| FoundTool {
            tool: tool.code(),
            count: *count,
            projects: (*tool == reader::Tool::ClaudeCodeNotes).then_some(collected.projects),
        })
        .collect();
    let mut skipped: Vec<SkippedCount> = rendered
        .skipped
        .iter()
        .map(|s| SkippedCount {
            reason: skip_code(s.reason),
            count: s.count,
        })
        .collect();
    skipped.extend(
        collected
            .refused
            .iter()
            .map(|(reason, count)| SkippedCount {
                reason: reason.code(),
                count: *count,
            }),
    );
    let mut left_out: Vec<LeftOutFile> = collected
        .left_out
        .iter()
        .map(|(name, why)| LeftOutFile {
            name: files::display_name(name),
            reason: why.code(),
        })
        .collect();
    left_out.extend(rendered.left_out.iter().map(|l| LeftOutFile {
        // Already cleaned and shortened by `render`; cleaning is idempotent.
        name: files::display_name(&l.name),
        reason: left_out_code(l.reason),
    }));
    tracing::info!(
        lines = rendered.lines,
        files_used = rendered.files_used,
        left_out_count = left_out.len(),
        "coding tool lines ready"
    );
    FindResult {
        text: rendered.text,
        found,
        skipped,
        left_out,
    }
}

fn skip_code(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::ProjectNote => "project_note",
        SkipReason::ReferenceNote => "reference_note",
        SkipReason::NoType => "no_type",
        SkipReason::Empty => "empty",
        SkipReason::WouldChange => "would_change",
    }
}

fn left_out_code(reason: LeftOutReason) -> &'static str {
    match reason {
        LeftOutReason::OverLimit => "over_limit",
        LeftOutReason::SecretLike => "secret_like",
    }
}

/// One coding-tools read at a time (security review M1): a second click
/// while a read runs is answered "busy" instead of starting a second thread
/// over the same files. Managed by the app; the permit travels into the
/// blocking thread, so it is given back only when that thread really ends,
/// even after the command stopped waiting for it.
#[derive(Clone, Debug)]
pub struct ReaderSlot(Arc<Semaphore>);

impl ReaderSlot {
    /// A free slot.
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(Semaphore::new(1)))
    }
}

impl Default for ReaderSlot {
    fn default() -> Self {
        Self::new()
    }
}

/// Start a read on a blocking thread if no other is running.
///
/// # Errors
///
/// [`ERR_BUSY`] while another read holds the slot.
pub fn start_read(
    slot: &ReaderSlot,
    places: Places,
    limits: Limits,
) -> Result<JoinHandle<FindResult>, &'static str> {
    let Ok(permit) = Arc::clone(&slot.0).try_acquire_owned() else {
        return Err(ERR_BUSY);
    };
    Ok(tokio::task::spawn_blocking(move || {
        let result = find(&places, &limits);
        drop(permit);
        result
    }))
}

/// `import_find_coding_tools` without the Tauri state: `places` `None`
/// (no home folder) finds nothing.
pub async fn import_find_coding_tools_inner(
    _entitled: &Entitled,
    slot: &ReaderSlot,
    places: Option<Places>,
) -> Result<FindResult, String> {
    let Some(places) = places else {
        return Ok(FindResult::default());
    };
    let limits = Limits::default();
    let wait = limits.budget.saturating_add(GRACE);
    let task = start_read(slot, places, limits).map_err(str::to_string)?;
    match tokio::time::timeout(wait, task).await {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(_)) => {
            tracing::warn!("coding tool reader stopped");
            Err(ERR_FAILED.to_string())
        }
        Err(_) => {
            tracing::warn!("coding tool reader ran out of time");
            Err(ERR_TIMEOUT.to_string())
        }
    }
}

#[tauri::command]
pub async fn import_find_coding_tools(
    entitlement: State<'_, Entitlement>,
    slot: State<'_, ReaderSlot>,
) -> Result<FindResult, String> {
    let entitled = entitlement.require().await?;
    import_find_coding_tools_inner(&entitled, slot.inner(), Places::from_env()).await
}

#[cfg(test)]
mod tests;
