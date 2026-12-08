//! The import step 1 command bodies (ADR-125 D-10). Each appends one
//! `TauriCommandInvoke` audit row with counts only, never text, on success
//! and on refusal (SP-6). Errors reach the desktop as stable codes.

use std::time::Instant;

use chrono::Utc;
use vault_core::VaultError;
use vault_mcp::ToolInvokeError;

use super::ops::row;
use crate::import::check::{self, CheckAnswer, SimilarItem};
use crate::import::save::{self, SaveAnswer, SaveItem};
use crate::import::undo::{self, ImportSummary, UndoAnswer};
use crate::VaultAdapter;

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A refusal's text for the desktop: the stable `import_*` code when there
/// is one, a generic code otherwise (detail stays in the local log).
fn code(e: &VaultError) -> String {
    match e {
        VaultError::InvalidInput(c) if c.starts_with("import_") => c.clone(),
        VaultError::InvalidInput(_) => "import_invalid".to_string(),
        _ => "import_failed".to_string(),
    }
}

async fn audit(
    adapter: &VaultAdapter,
    tool: &'static str,
    started: Instant,
    n: usize,
    error: Option<&VaultError>,
) {
    let mut details = row(tool, started, count(n), 1);
    details.error = error.map(ToolInvokeError::from_vault_error);
    let _ = adapter.append_tauri_command_audit(details).await;
}

/// `import_check`: the review lanes for a paste.
pub async fn import_check(adapter: &VaultAdapter, text: String) -> Result<CheckAnswer, String> {
    let started = Instant::now();
    match check::check(adapter, &text, Utc::now()).await {
        Ok(answer) => {
            audit(adapter, "import_check", started, answer.items.len(), None).await;
            Ok(answer)
        }
        Err(Ok(refusal)) => {
            let e = VaultError::InvalidInput(refusal.code().to_string());
            audit(adapter, "import_check", started, 0, Some(&e)).await;
            Err(refusal.code().to_string())
        }
        Err(Err(e)) => {
            tracing::warn!(
                target: "vault_app::import",
                error_kind = crate::import::error_kind(&e),
                "import check failed"
            );
            audit(adapter, "import_check", started, 0, Some(&e)).await;
            Err(code(&e))
        }
    }
}

/// `import_similar`: the nearest memory for up to 25 lines.
pub async fn import_similar(
    adapter: &VaultAdapter,
    boundary: String,
    texts: Vec<String>,
) -> Result<Vec<SimilarItem>, String> {
    let started = Instant::now();
    let result = check::similar(adapter, &boundary, texts).await;
    let n = result
        .as_ref()
        .map_or(0, |v| v.iter().filter(|i| i.similar.is_some()).count());
    audit(adapter, "import_similar", started, n, result.as_ref().err()).await;
    result.map_err(|e| code(&e))
}

/// `import_save`: save one chunk. Runs to the end in its own task even if
/// the desktop stops waiting (ADR-125 D-8), so a chunk is never cut short,
/// and holds the import lock, so a retry waits for it and then adds nothing.
pub async fn import_save(
    adapter: std::sync::Arc<crate::Application>,
    lock: std::sync::Arc<tokio::sync::Mutex<()>>,
    batch_id: Option<String>,
    source_kind: String,
    boundary: String,
    items: Vec<SaveItem>,
) -> Result<SaveAnswer, String> {
    let task = tokio::spawn(async move {
        let adapter = adapter.adapter();
        let started = Instant::now();
        let result = save::save_serialized(
            &lock,
            adapter,
            batch_id,
            &source_kind,
            &boundary,
            items,
            Utc::now(),
        )
        .await;
        let n = result.as_ref().map_or(0, |a| a.added.len());
        audit(adapter, "import_save", started, n, result.as_ref().err()).await;
        result.map_err(|e| code(&e))
    });
    task.await
        .unwrap_or_else(|_| Err("import_failed".to_string()))
}

/// `import_undo`: undo a whole import. Like a save, it holds the import lock
/// and runs to the end in its own task.
pub async fn import_undo(
    adapter: std::sync::Arc<crate::Application>,
    lock: std::sync::Arc<tokio::sync::Mutex<()>>,
    batch_id: String,
) -> Result<UndoAnswer, String> {
    let task = tokio::spawn(async move {
        let adapter = adapter.adapter();
        let started = Instant::now();
        let result = undo::undo_serialized(&lock, adapter, &batch_id, Utc::now()).await;
        let n = result.as_ref().map_or(0, |a| a.removed);
        audit(adapter, "import_undo", started, n, result.as_ref().err()).await;
        result.map_err(|e| code(&e))
    });
    task.await
        .unwrap_or_else(|_| Err("import_failed".to_string()))
}

/// `import_list`: the imports, newest first.
pub async fn import_list(adapter: &VaultAdapter) -> Result<Vec<ImportSummary>, String> {
    let started = Instant::now();
    let result = undo::list(adapter).await;
    let n = result.as_ref().map_or(0, Vec::len);
    audit(adapter, "import_list", started, n, result.as_ref().err()).await;
    result.map_err(|e| code(&e))
}
