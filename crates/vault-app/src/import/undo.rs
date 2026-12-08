//! Undo a whole import, and list the imports (ADR-125 D-10, D-12).
//!
//! Undo finds the import's facts by `metadata.import.batch` (not only by
//! the fingerprint table), moves every one that is still its own memory to
//! Recently deleted (restorable for 30 days), leaves facts the nightly
//! tidy-up has already merged into others, and brings back any older fact
//! that only the import's facts had retired. It can never touch a memory
//! the import did not create, except to bring back one it retired.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::Serialize;
use vault_core::{Memory, MemoryId, VaultError, VaultResult};
use vault_storage::{BinBy, ImportBatch, MemoryFilter, RETIRED_BY_KEY};

use crate::VaultAdapter;

/// What an undo did.
#[derive(Debug, Clone, Default, Serialize)]
pub struct UndoAnswer {
    /// Facts moved to Recently deleted.
    pub removed: usize,
    /// Facts the nightly tidy-up had already combined with others; left.
    pub already_combined: usize,
    /// Older facts brought back because only this import had retired them.
    pub restored: usize,
}

fn batch_of(m: &Memory) -> Option<&str> {
    m.metadata.get("import")?.get("batch")?.as_str()
}

fn retired_by(m: &Memory) -> Vec<MemoryId> {
    m.metadata
        .get(RETIRED_BY_KEY)
        .and_then(serde_json::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()))
                .collect()
        })
        .unwrap_or_default()
}

/// Undo the import `batch_id`.
///
/// # Errors
///
/// [`VaultError::InvalidInput`] `import_unknown_batch` / `import_batch_undone`;
/// storage errors otherwise (facts already moved stay moved; a retry
/// finishes the rest).
pub async fn undo(
    adapter: &VaultAdapter,
    batch_id: &str,
    now: DateTime<Utc>,
) -> VaultResult<UndoAnswer> {
    let storage = adapter.storage();
    let batch = storage
        .import_batch(batch_id)
        .await?
        .ok_or_else(|| VaultError::InvalidInput("import_unknown_batch".into()))?;
    if batch.undone_at.is_some() {
        return Err(VaultError::InvalidInput("import_batch_undone".into()));
    }

    let everything = storage
        .list_memories(
            MemoryFilter {
                include_superseded: true,
                include_archived: true,
                ..MemoryFilter::default()
            },
            None,
        )
        .await?;
    let members: Vec<&Memory> = everything
        .iter()
        .filter(|m| batch_of(m) == Some(batch_id))
        .collect();
    let member_ids: HashSet<MemoryId> = members.iter().map(|m| m.id).collect();

    let mut answer = UndoAnswer::default();
    let mut removed_ids = Vec::new();
    for m in &members {
        if m.superseded_by.is_some() {
            answer.already_combined += 1;
            continue;
        }
        adapter.delete_as(m.id, BinBy::User).await?;
        removed_ids.push(m.id);
        answer.removed += 1;
    }

    // D-12: bring back what only this import retired.
    for m in &everything {
        if m.valid_until.is_none() || member_ids.contains(&m.id) {
            continue;
        }
        let winners: Vec<MemoryId> = retired_by(m)
            .into_iter()
            .filter(|w| member_ids.contains(w))
            .collect();
        if winners.is_empty() {
            continue;
        }
        if storage
            .release_retirement(m.id, winners, format!("import {batch_id} undone"))
            .await?
        {
            answer.restored += 1;
        }
    }

    storage.forget_import_items(removed_ids).await?;
    storage.mark_import_batch_undone(batch_id, now).await?;
    Ok(answer)
}

/// One import for the "Your imports" list.
#[derive(Debug, Clone, Serialize)]
pub struct ImportSummary {
    /// The batch id.
    pub id: String,
    /// Where it came from.
    pub source_kind: String,
    /// The area it went to.
    pub boundary: String,
    /// When (RFC 3339).
    pub created_at: String,
    /// Facts saved.
    pub added: u32,
    /// Facts skipped.
    pub skipped: u32,
    /// When it was undone, if it was (RFC 3339).
    pub undone_at: Option<String>,
}

impl From<ImportBatch> for ImportSummary {
    fn from(b: ImportBatch) -> Self {
        Self {
            id: b.id,
            source_kind: b.source_kind,
            boundary: b.boundary,
            created_at: b.created_at.to_rfc3339(),
            added: b.added,
            skipped: b.skipped,
            undone_at: b.undone_at.map(|t| t.to_rfc3339()),
        }
    }
}

/// The imports, newest first.
///
/// # Errors
///
/// Storage errors.
pub async fn list(adapter: &VaultAdapter) -> VaultResult<Vec<ImportSummary>> {
    Ok(adapter
        .storage()
        .list_import_batches()
        .await?
        .into_iter()
        .map(ImportSummary::from)
        .collect())
}
