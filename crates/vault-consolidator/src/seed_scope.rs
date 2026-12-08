//! Which facts seed a consolidation run's comparisons (ADR-082, ADR-123).
//!
//! A seed is a fact the run re-examines: Phase 1 looks for its merge
//! neighbours and Phase 2b for its contradiction partners. The scope picks
//! the seeds only. Every seed is still compared against the WHOLE active
//! vault (the cross-corpus invariant, ADR-082 §D4).

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use vault_core::{Boundary, Memory, MemoryId, VaultResult};
use vault_storage::{MemoryFilter, StorageBackend};

/// The set of facts that seed one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedScope {
    /// Every active fact seeds: the full sweep (cold start, deep clean).
    All,
    /// Facts created at or after the watermark (ADR-082's incremental run).
    Since(DateTime<Utc>),
    /// Exactly these facts seed: one slice of the backlog (ADR-123). A fact
    /// that left the active set since the slice was chosen (merged away or
    /// retired) simply does not seed. Facts created during the run are never
    /// in it, so a merge result is examined by the next night, as before.
    Only(BTreeSet<MemoryId>),
}

impl SeedScope {
    /// `true` for every scope except the full sweep: the run compares its
    /// seeds against the active set through the vector index instead of
    /// all-pairs in memory.
    #[must_use]
    pub fn is_incremental(&self) -> bool {
        !matches!(self, SeedScope::All)
    }
}

impl From<Option<DateTime<Utc>>> for SeedScope {
    /// The pre-ADR-123 `since` argument: `None` = full sweep.
    fn from(since: Option<DateTime<Utc>>) -> Self {
        match since {
            None => SeedScope::All,
            Some(ts) => SeedScope::Since(ts),
        }
    }
}

/// The active (not superseded, not archived, not retired) seed facts of one
/// boundary for `scope`.
///
/// # Errors
///
/// Propagates the storage enumeration error.
pub(crate) async fn seed_facts(
    storage: &StorageBackend,
    boundary: &Boundary,
    scope: &SeedScope,
) -> VaultResult<Vec<Memory>> {
    let since = match scope {
        SeedScope::Since(ts) => Some(*ts),
        SeedScope::All | SeedScope::Only(_) => None,
    };
    if let SeedScope::Only(ids) = scope {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
    }
    let facts = storage
        .list_memories(
            MemoryFilter {
                boundary: Some(boundary.clone()),
                since,
                ..MemoryFilter::default()
            },
            None,
        )
        .await?
        .into_iter()
        // A retired fact is out of the current truth and never re-seeds.
        .filter(|m| m.valid_until.is_none())
        .filter(|m| match scope {
            SeedScope::Only(ids) => ids.contains(&m.id),
            SeedScope::All | SeedScope::Since(_) => true,
        })
        .collect();
    Ok(facts)
}
