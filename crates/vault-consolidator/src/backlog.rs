//! The nightly tidy-up works through its backlog in slices (ADR-123).
//!
//! Before ADR-123 one run examined every fact created since the last fully
//! successful run, under one 30-minute timeout, and the watermark moved only
//! when the WHOLE pipeline finished. A backlog bigger than one night (an
//! import of 1,000 facts) timed out every night, the watermark never moved,
//! and the vault stopped finishing its nightly run for good.
//!
//! Now the run takes the backlog oldest first in slices of
//! [`BacklogBudget::slice_size`] facts and saves its place in the queue (the
//! cursor, migration 0011) after every finished slice. A run that is stopped
//! keeps every slice it finished. No new slice starts after
//! [`BacklogBudget::stop_new_slices_at`], and at most
//! [`BacklogBudget::max_seeds`] facts seed per night (BRD §5.6
//! `max_memories_per_run`).
//!
//! Small vaults are unchanged: a cold start whose whole backlog fits in one
//! slice takes the proven full-sweep path.

use std::collections::BTreeSet;
use std::time::Instant;

use chrono::{DateTime, Utc};
use tracing::instrument;
use uuid::Uuid;
use vault_core::{MemoryId, VaultResult};
use vault_storage::MemoryFilter;

use crate::consolidator::{ConsolidationReport, Consolidator};
use crate::seed_scope::SeedScope;

/// Facts per slice. The binding limit is that ONE slice must always finish
/// inside one night, or the cursor never moves and the run wedges again: a
/// new fact with close neighbours costs up to ~5 minutes on a laptop (three
/// contradiction judgements at up to 80 s, a merge at ~52 s; research
/// `01-our-vault.md` Q19), so 5 facts fit a 30-minute run even in the worst
/// case, where 25 would not (independent review, s135). The per-slice
/// overhead (a few SQLite scans, a checkpoint) is well under a second.
pub const DEFAULT_SLICE_SIZE: usize = 5;

/// Limits for one night's backlog work.
#[derive(Clone, Debug)]
pub struct BacklogBudget {
    /// Facts per slice.
    pub slice_size: usize,
    /// At most this many facts seed in one night.
    pub max_seeds: usize,
    /// No new slice starts at or after this instant. `None` = no limit.
    pub stop_new_slices_at: Option<Instant>,
}

/// What one night's backlog work did.
#[derive(Debug, Clone)]
pub struct BacklogRun {
    /// The slices' reports folded into one (counts summed, conflicts joined).
    pub report: ConsolidationReport,
    /// Slices run (the full-sweep path and the empty Phase-4-only run count
    /// as one).
    pub slices: usize,
    /// Facts that seeded this night.
    pub seeds: usize,
    /// `true` when nothing older than this run's start is left; the cursor
    /// then sits at `(run_started_at, nil)`.
    pub drained: bool,
}

/// The cursor's starting point when no run has ever saved one.
fn cold_start_cursor() -> (DateTime<Utc>, MemoryId) {
    (DateTime::<Utc>::UNIX_EPOCH, MemoryId(Uuid::nil()))
}

impl Consolidator {
    /// The BRD §5.6 per-run cap, for the app layer's [`BacklogBudget`].
    #[must_use]
    pub fn max_memories_per_run(&self) -> usize {
        self.config.max_memories_per_run
    }

    /// Run one night's tidy-up over the backlog in slices (ADR-123).
    ///
    /// `run_started_at` bounds the backlog: a fact created after it is left
    /// for the next night (as the old watermark did). Each slice runs the full
    /// [`Self::run_consolidation_scoped`] with [`SeedScope::Only`]; the cursor
    /// is saved after it finishes. If no slice runs (nothing new), one empty
    /// run still happens so Phase 4 (decay, archive) runs every night as
    /// before.
    ///
    /// # Errors
    ///
    /// A slice's error is returned after the slices before it have saved
    /// their place; a cursor write failure is returned (the next night redoes
    /// that slice, which is safe).
    #[instrument(skip(self, budget))]
    pub async fn run_backlog(
        &self,
        run_started_at: DateTime<Utc>,
        budget: BacklogBudget,
    ) -> VaultResult<BacklogRun> {
        let slice_size = budget.slice_size.max(1);
        let saved = match self.storage.get_consolidation_cursor().await {
            Ok(c) => c,
            Err(e) => {
                // Fail open to the start of the queue: slower, never a
                // missed merge or contradiction.
                tracing::warn!(
                    target: "vault_consolidator::backlog",
                    error = %e,
                    "could not read the saved place; starting from the beginning"
                );
                None
            }
        };
        let upper = (run_started_at, MemoryId(Uuid::nil()));
        let mut cursor = saved.unwrap_or_else(cold_start_cursor);

        // Small vault, cold start: the proven full-sweep path, unchanged.
        if saved.is_none() {
            let first = self.next_slice(cursor, upper, slice_size + 1).await?;
            if first.len() <= slice_size {
                let report = self.run_consolidation_scoped(SeedScope::All).await?;
                self.finish_drained(run_started_at).await?;
                return Ok(BacklogRun {
                    report,
                    slices: 1,
                    seeds: first.len(),
                    drained: true,
                });
            }
        }

        let mut folded: Option<ConsolidationReport> = None;
        let mut slices = 0usize;
        let mut seeds = 0usize;
        let mut drained = false;
        loop {
            if seeds >= budget.max_seeds {
                tracing::info!(
                    target: "vault_consolidator::backlog",
                    seeds,
                    "nightly cap reached; the rest continues next night"
                );
                break;
            }
            if budget
                .stop_new_slices_at
                .is_some_and(|t| Instant::now() >= t)
            {
                tracing::info!(
                    target: "vault_consolidator::backlog",
                    slices,
                    seeds,
                    "slice stop time reached; the rest continues next night"
                );
                break;
            }
            let take = slice_size.min(budget.max_seeds - seeds);
            let slice = self.next_slice(cursor, upper, take).await?;
            let Some(&end) = slice.last() else {
                drained = true;
                break;
            };
            let ids: BTreeSet<MemoryId> = slice.iter().map(|(_, id)| *id).collect();
            let report = self.run_consolidation_scoped(SeedScope::Only(ids)).await?;
            self.storage.set_consolidation_cursor(end).await?;
            cursor = end;
            slices += 1;
            seeds += slice.len();
            tracing::info!(
                target: "vault_consolidator::backlog",
                slice = slices,
                seeds = slice.len(),
                "slice finished; place saved"
            );
            folded = Some(match folded {
                None => report,
                Some(acc) => fold(acc, report),
            });
        }

        if drained {
            self.finish_drained(run_started_at).await?;
        }
        let report = match folded {
            Some(r) => r,
            // Nothing seeded tonight: still run Phase 4 (decay, archive).
            None => {
                slices = 1;
                self.run_consolidation_scoped(SeedScope::Only(BTreeSet::new()))
                    .await?
            }
        };
        Ok(BacklogRun {
            report,
            slices,
            seeds,
            drained,
        })
    }

    /// The next `limit` active facts strictly after `cursor` and before
    /// `upper`, oldest first, as `(created_at, id)`.
    async fn next_slice(
        &self,
        cursor: (DateTime<Utc>, MemoryId),
        upper: (DateTime<Utc>, MemoryId),
        limit: usize,
    ) -> VaultResult<Vec<(DateTime<Utc>, MemoryId)>> {
        Ok(self
            .storage
            .list_memories(
                MemoryFilter {
                    after: Some(cursor),
                    before: Some(upper),
                    ..MemoryFilter::default()
                },
                Some(limit),
            )
            .await?
            .into_iter()
            .map(|m| (m.created_at, m.id))
            .collect())
    }

    /// The backlog is empty up to `run_started_at`: move the cursor there (a
    /// fact saved during the run is picked up next night) and keep the old
    /// watermark in step, so an older app version that reads only the
    /// watermark does not redo the whole vault.
    async fn finish_drained(&self, run_started_at: DateTime<Utc>) -> VaultResult<()> {
        self.storage
            .set_consolidation_cursor((run_started_at, MemoryId(Uuid::nil())))
            .await?;
        if let Err(e) = self
            .storage
            .set_consolidation_watermark(run_started_at)
            .await
        {
            tracing::warn!(
                target: "vault_consolidator::backlog",
                error = %e,
                "backlog drained but the legacy watermark write failed"
            );
        }
        Ok(())
    }
}

/// Fold a later slice's report into the night's report.
fn fold(mut acc: ConsolidationReport, next: ConsolidationReport) -> ConsolidationReport {
    // Each slice counts the whole active vault, not its own seeds: keep the
    // largest rather than summing the same facts several times.
    acc.memories_processed = acc.memories_processed.max(next.memories_processed);
    acc.memories_merged += next.memories_merged;
    acc.contradictions_resolved += next.contradictions_resolved;
    acc.contradictions_auto_resolved += next.contradictions_auto_resolved;
    acc.memories_archived += next.memories_archived;
    acc.memories_decayed += next.memories_decayed;
    acc.clusters_deduped += next.clusters_deduped;
    acc.memories_deduped += next.memories_deduped;
    acc.clusters_skipped += next.clusters_skipped;
    acc.duration += next.duration;
    acc.conflicts_for_user_review
        .extend(next.conflicts_for_user_review);
    // Undo works per slice (CLI); the report points at the latest one.
    if next.checkpoint_id.is_some() {
        acc.checkpoint_id = next.checkpoint_id;
    }
    if !next.summary_markdown.is_empty() {
        if !acc.summary_markdown.is_empty() {
            acc.summary_markdown.push_str("\n\n---\n\n");
        }
        acc.summary_markdown.push_str(&next.summary_markdown);
    }
    acc
}
