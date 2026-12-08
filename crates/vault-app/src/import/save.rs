//! Save what the user kept (ADR-125 D-6, D-8).
//!
//! The desktop is untrusted (SP-7): every item is re-validated, its date
//! re-read, its `valid_from` worked out here, and both duplicate checks run
//! again before each write, so a retried chunk adds nothing. A fingerprint
//! is recorded only AFTER its memory is written (the purge sweep removes a
//! fingerprint whose memory is gone, so recording it first could lose it).

use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;
use vault_connectors::import::flags::is_hidden;
use vault_connectors::import::MAX_FACT_CHARS;
use vault_core::{Boundary, MemoryType, NewMemory, VaultError, VaultResult};
use vault_mcp::Adapter;
use vault_storage::MemoryFilter;

use super::{
    canonical, dated_valid_from, fingerprint, known_facts, oldest_valid_from, today,
    undated_valid_from, IMPORT_SOURCE_AGENT, MAX_SAVE_ITEMS, SOURCE_KINDS,
};
use crate::normalization::normalize_for_canonical_save;
use crate::VaultAdapter;

/// One fact to save, as the desktop sends it back from the review.
#[derive(Debug, Clone, Deserialize, Serialize, schemars::JsonSchema)]
pub struct SaveItem {
    /// Line in the paste (reported back, stored in metadata).
    pub line_no: usize,
    /// The fact (possibly edited by the user).
    pub text: String,
    /// `YYYY-MM-DD`, if the line had a date.
    #[serde(default)]
    pub date: Option<String>,
}

/// Why one item was not saved (stable codes; never the item's text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// Empty, NUL, or nothing left after cleaning.
    Unusable,
    /// Longer than the parser's fact limit.
    TooLong,
    /// A date that cannot be read.
    BadDate,
    /// Already a memory.
    AlreadyKnown,
    /// An earlier import (or this one) saved it.
    ImportedBefore,
    /// The save itself failed (logged, without content).
    Failed,
    /// A dated fact sent after this import already saved undated ones: the
    /// undated ones would then look newer than it (D-6). The desktop sends
    /// dated facts first, so only a misbehaving client sees this.
    DatedAfterUndated,
}

/// One skipped item.
#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    /// Its line in the paste.
    pub line_no: usize,
    /// Why.
    pub reason: SkipReason,
}

/// The answer to one save chunk.
#[derive(Debug, Clone, Serialize)]
pub struct SaveAnswer {
    /// The batch (new on the first chunk).
    pub batch_id: String,
    /// Lines saved.
    pub added: Vec<usize>,
    /// Lines not saved, with the reason.
    pub skipped: Vec<Skipped>,
}

/// Save one chunk of an import.
///
/// The desktop sends every dated item before any undated one, so undated
/// facts are dated before the import's own dated facts as well as before
/// the vault's (the oldest active `valid_from` is read live per chunk).
///
/// # Errors
///
/// [`VaultError::InvalidInput`] with a stable code for a bad request
/// (`import_bad_source`, `import_unknown_area`, `import_too_many_items`,
/// `import_unknown_batch`, `import_batch_undone`, `import_batch_mismatch`);
/// storage errors otherwise. Per-item problems are reported in the answer.
pub async fn save(
    adapter: &VaultAdapter,
    batch_id: Option<String>,
    source_kind: &str,
    boundary: &str,
    items: Vec<SaveItem>,
    now: DateTime<Utc>,
) -> VaultResult<SaveAnswer> {
    if !SOURCE_KINDS.contains(&source_kind) {
        return Err(VaultError::InvalidInput("import_bad_source".into()));
    }
    if items.len() > MAX_SAVE_ITEMS {
        return Err(VaultError::InvalidInput("import_too_many_items".into()));
    }
    if items.is_empty() {
        // No empty batch in "Your imports".
        return Err(VaultError::InvalidInput("import_empty".into()));
    }
    let area = Boundary::new(boundary)
        .map_err(|_| VaultError::InvalidInput("import_unknown_area".into()))?;
    let areas = adapter.list_boundaries().await?;
    if !areas.iter().any(|b| b.boundary == area) {
        return Err(VaultError::InvalidInput("import_unknown_area".into()));
    }

    let storage = adapter.storage();
    let continuing = batch_id.is_some();
    let batch_id = match batch_id {
        None => {
            let id = Uuid::new_v4().to_string();
            storage
                .create_import_batch(&id, source_kind, boundary, now)
                .await?;
            id
        }
        Some(id) => {
            let batch = storage
                .import_batch(&id)
                .await?
                .ok_or_else(|| VaultError::InvalidInput("import_unknown_batch".into()))?;
            if batch.undone_at.is_some() {
                return Err(VaultError::InvalidInput("import_batch_undone".into()));
            }
            if batch.source_kind != source_kind || batch.boundary != boundary {
                return Err(VaultError::InvalidInput("import_batch_mismatch".into()));
            }
            id
        }
    };

    let facts = known_facts(storage).await?;
    let mut known: HashSet<String> = facts.iter().map(|m| canonical(&m.content)).collect();
    let oldest_active = oldest_valid_from(&facts);
    let today = today(now);

    // Clean and date every item first, so the chunk's own oldest dated line
    // bounds its undated ones.
    let mut prepared = Vec::with_capacity(items.len());
    let mut skipped = Vec::new();
    for item in items {
        match prepare(&item, today, now) {
            Ok(p) => prepared.push(p),
            Err(reason) => skipped.push(Skipped {
                line_no: item.line_no,
                reason,
            }),
        }
    }
    // D-6 across chunks: once this import holds undated facts, a later dated
    // fact could be older than them, so it is refused rather than allowed
    // to make the undated ones look newer.
    if continuing && prepared.iter().any(|p| p.valid_from.is_some()) {
        let batch_has_undated = storage
            .list_memories(
                MemoryFilter {
                    include_superseded: true,
                    include_archived: true,
                    ..MemoryFilter::default()
                },
                None,
            )
            .await?
            .iter()
            .any(|m| {
                m.metadata.get("import").is_some_and(|i| {
                    i.get("batch").and_then(serde_json::Value::as_str) == Some(batch_id.as_str())
                        && i.get("date").is_some_and(serde_json::Value::is_null)
                })
            });
        if batch_has_undated {
            prepared.retain(|p| {
                if p.valid_from.is_some() {
                    skipped.push(Skipped {
                        line_no: p.line_no,
                        reason: SkipReason::DatedAfterUndated,
                    });
                    false
                } else {
                    true
                }
            });
        }
    }
    let oldest_dated = prepared.iter().filter_map(|p| p.valid_from).min();
    let undated = undated_valid_from(oldest_active, oldest_dated, now);

    let fps: Vec<[u8; 32]> = prepared.iter().map(|p| fingerprint(&p.text)).collect();
    let mut imported = storage.known_import_fingerprints(fps.clone()).await?;

    let mut added = Vec::new();
    for (p, fp) in prepared.into_iter().zip(fps) {
        let canon = canonical(&p.text);
        if imported.contains(&fp) {
            skipped.push(Skipped {
                line_no: p.line_no,
                reason: SkipReason::ImportedBefore,
            });
            continue;
        }
        if known.contains(&canon) {
            skipped.push(Skipped {
                line_no: p.line_no,
                reason: SkipReason::AlreadyKnown,
            });
            continue;
        }
        let new_memory = NewMemory {
            content: p.text,
            memory_type: MemoryType::Semantic,
            boundary: area.clone(),
            source_agent: Some(IMPORT_SOURCE_AGENT.to_string()),
            confidence: 0.9,
            valid_from: Some(p.valid_from.unwrap_or(undated)),
            valid_until: None,
            metadata: json!({
                "import": {
                    "batch": batch_id,
                    "source": source_kind,
                    "line": p.line_no,
                    "date": p.date.map(|d| d.format("%Y-%m-%d").to_string()),
                }
            }),
        };
        match adapter.write(new_memory).await {
            Ok(memory_id) => {
                // After the write (see the module note).
                storage.record_import_item(fp, &batch_id, memory_id).await?;
                imported.insert(fp);
                known.insert(canon);
                added.push(p.line_no);
            }
            Err(e) => {
                tracing::warn!(
                    target: "vault_app::import",
                    line_no = p.line_no,
                    error_kind = super::error_kind(&e),
                    "an imported fact could not be saved"
                );
                skipped.push(Skipped {
                    line_no: p.line_no,
                    reason: SkipReason::Failed,
                });
            }
        }
    }

    let added_n = u32::try_from(added.len()).unwrap_or(u32::MAX);
    let skipped_n = u32::try_from(skipped.len()).unwrap_or(u32::MAX);
    storage
        .add_to_import_batch(&batch_id, added_n, skipped_n)
        .await?;
    skipped.sort_by_key(|s| s.line_no);
    Ok(SaveAnswer {
        batch_id,
        added,
        skipped,
    })
}

/// A cleaned, dated item.
struct Prepared {
    line_no: usize,
    text: String,
    date: Option<NaiveDate>,
    valid_from: Option<DateTime<Utc>>,
}

fn prepare(item: &SaveItem, today: NaiveDate, now: DateTime<Utc>) -> Result<Prepared, SkipReason> {
    if item.text.contains('\0') {
        return Err(SkipReason::Unusable);
    }
    let cleaned: String = item.text.chars().filter(|c| !is_hidden(*c)).collect();
    if cleaned.chars().count() > MAX_FACT_CHARS {
        return Err(SkipReason::TooLong);
    }
    let text = normalize_for_canonical_save(&cleaned).map_err(|_| SkipReason::Unusable)?;
    // Normalization can lengthen a fact ("I" becomes "The user").
    if text.chars().count() > MAX_FACT_CHARS {
        return Err(SkipReason::TooLong);
    }
    let date = match item.date.as_deref() {
        None | Some("") => None,
        Some(s) => {
            let d = NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| SkipReason::BadDate)?;
            let earliest = NaiveDate::from_ymd_opt(1900, 1, 1).ok_or(SkipReason::BadDate)?;
            if d < earliest {
                return Err(SkipReason::BadDate);
            }
            Some(d.min(today))
        }
    };
    Ok(Prepared {
        line_no: item.line_no,
        text,
        date,
        valid_from: date.map(|d| dated_valid_from(d, now)),
    })
}

/// [`save`] holding the import lock (ADR-125 D-8): two saves (a retry, a
/// double click) never run at once, so the second finds the first's facts
/// already saved. The admin op calls this.
///
/// # Errors
///
/// As [`save`].
pub async fn save_serialized(
    lock: &tokio::sync::Mutex<()>,
    adapter: &VaultAdapter,
    batch_id: Option<String>,
    source_kind: &str,
    boundary: &str,
    items: Vec<SaveItem>,
    now: DateTime<Utc>,
) -> VaultResult<SaveAnswer> {
    let _held = lock.lock().await;
    save(adapter, batch_id, source_kind, boundary, items, now).await
}
