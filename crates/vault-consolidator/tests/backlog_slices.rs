//! ADR-123: the nightly tidy-up works through a big backlog in slices.
//!
//! These pin the guarantees that stop a large import from wedging the nightly
//! run for good: the saved place moves after every finished slice, a stopped
//! run keeps the slices it finished, the next night resumes where it left
//! off, the nightly cap and the slice stop time hold, a fact saved during the
//! run waits for the next night, and a slice seed still pairs with an old
//! fact outside the slice (the cross-corpus invariant).
//!
//! A deterministic keyed embedder (basis vector per `kN` tag) keeps every
//! fact orthogonal unless it shares a tag, so no LLM call is needed: the
//! tests measure the queue, not the model.

mod common;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use common::ScriptedLlmProvider;
use uuid::Uuid;
use vault_consolidator::{
    find_candidate_clusters_scoped, BacklogBudget, Consolidator, ConsolidatorConfig, SeedScope,
};
use vault_core::{Boundary, Memory, MemoryId, MemoryType, NewMemory, VaultResult};
use vault_embedding::{EmbeddingProvider, EMBEDDING_DIM};
use vault_storage::{RetryWorker, SqlCipherKey, StepResult, StorageBackend};

const TEST_AT_REST_KEY: [u8; 32] = [0xab; 32];

/// `kN` selects basis vector N. Content containing "slow" stalls for a long
/// time, standing in for a slow model so a hard timeout fires mid-slice.
struct KeyedEmbedder;

#[async_trait]
impl EmbeddingProvider for KeyedEmbedder {
    async fn embed(&self, text: &str) -> VaultResult<Vec<f32>> {
        if text.contains("slow") {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
        let idx = text
            .split_whitespace()
            .next()
            .and_then(|t| t.strip_prefix('k'))
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(0)
            % EMBEDDING_DIM;
        let mut v = vec![0.0_f32; EMBEDDING_DIM];
        v[idx] = 1.0;
        Ok(v)
    }
}

async fn open_storage() -> (Arc<StorageBackend>, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let storage = StorageBackend::open_with_at_rest_key(
        &dir.path().join("metadata.db"),
        &dir.path().join("vectors"),
        &dir.path().join("graph.duckdb"),
        SqlCipherKey::new("backlog-test"),
        EMBEDDING_DIM,
        &TEST_AT_REST_KEY,
    )
    .await
    .expect("open StorageBackend");
    (Arc::new(storage), dir)
}

fn consolidator(storage: &Arc<StorageBackend>) -> Consolidator {
    Consolidator::new(
        storage.clone(),
        Arc::new(ScriptedLlmProvider::new("no-llm", Vec::new())),
        Arc::new(KeyedEmbedder),
        ConsolidatorConfig::default(),
    )
}

/// Write a fact with an explicit `created_at` (the embedding is computed
/// without the slow stall, so writing never waits).
async fn write_fact_at(storage: &StorageBackend, content: &str, at: DateTime<Utc>) -> MemoryId {
    let mut memory = Memory::try_new(NewMemory {
        content: content.into(),
        memory_type: MemoryType::Semantic,
        boundary: Boundary::new("personal").expect("boundary"),
        source_agent: None,
        confidence: 0.9,
        valid_from: None,
        valid_until: None,
        metadata: serde_json::json!({}),
    })
    .expect("valid memory");
    memory.created_at = at;
    let embedding = KeyedEmbedder
        .embed(&content.replace("slow", "s-l-o-w"))
        .await
        .expect("embed");
    storage
        .write_memory(&memory, &embedding)
        .await
        .expect("write_memory");
    memory.id
}

/// `n` distinct facts sharing one `created_at` (an import), in queue order.
async fn import(storage: &StorageBackend, n: usize, at: DateTime<Utc>) -> Vec<MemoryId> {
    let mut ids = Vec::new();
    for i in 0..n {
        ids.push(write_fact_at(storage, &format!("k{} imported fact {i}", i + 1), at).await);
    }
    ids.sort();
    ids
}

async fn drain(storage: &StorageBackend) {
    let mut worker = RetryWorker::new(storage.clone());
    let drain_at = Utc::now() + Duration::seconds(60);
    for _ in 0..500 {
        match worker.step_at(drain_at).await.expect("worker step_at") {
            StepResult::Idle => return,
            StepResult::SucceededEntry { .. } => {}
            other => panic!("unexpected worker outcome during drain: {other:?}"),
        }
    }
    panic!("cascade drain did not reach Idle");
}

fn budget(slice_size: usize, max_seeds: usize) -> BacklogBudget {
    BacklogBudget {
        slice_size,
        max_seeds,
        stop_new_slices_at: None,
    }
}

fn nil() -> MemoryId {
    MemoryId(Uuid::nil())
}

/// A whole backlog that fits in one night: every slice runs, the cursor
/// lands on the run's start (so the next night only sees newer facts), and
/// the legacy watermark moves with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_night_drains_the_backlog_and_parks_at_the_run_start() {
    let (storage, _dir) = open_storage().await;
    let at = Utc::now() - Duration::minutes(5);
    import(&storage, 12, at).await;
    let run_started_at = Utc::now();

    let run = consolidator(&storage)
        .run_backlog(run_started_at, budget(5, 1000))
        .await
        .expect("run_backlog");

    assert!(run.drained);
    assert_eq!(run.seeds, 12);
    assert_eq!(run.slices, 3, "5 + 5 + 2");
    assert_eq!(
        storage.get_consolidation_cursor().await.unwrap(),
        Some((run_started_at, nil()))
    );
    assert_eq!(
        storage.get_consolidation_watermark().await.unwrap(),
        Some(run_started_at)
    );
}

/// The nightly cap holds; the next night resumes exactly where the last one
/// stopped, and the facts of an import that share one `created_at` are split
/// across nights with no repeat and no gap.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_nightly_cap_holds_and_the_next_night_resumes() {
    let (storage, _dir) = open_storage().await;
    let at = Utc::now() - Duration::minutes(5);
    let ids = import(&storage, 12, at).await;
    let c = consolidator(&storage);

    let night1 = c
        .run_backlog(Utc::now(), budget(4, 8))
        .await
        .expect("night 1");
    assert!(!night1.drained);
    assert_eq!(night1.seeds, 8, "the cap of 8 holds");
    assert_eq!(
        storage.get_consolidation_cursor().await.unwrap(),
        Some((at, ids[7])),
        "the place is saved at the 8th fact of the import"
    );

    let night2_start = Utc::now();
    let night2 = c
        .run_backlog(night2_start, budget(4, 8))
        .await
        .expect("night 2");
    assert!(night2.drained);
    assert_eq!(night2.seeds, 4, "only the 4 facts night 1 did not reach");
    assert_eq!(
        storage.get_consolidation_cursor().await.unwrap(),
        Some((night2_start, nil()))
    );
}

/// A run stopped mid-slice (the hard timeout) keeps every slice it finished:
/// the cursor sits at the end of slice 1, and the next night starts at slice 2.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_timeout_mid_slice_keeps_the_finished_slices() {
    let (storage, _dir) = open_storage().await;
    let at = Utc::now() - Duration::minutes(5);
    let mut facts = Vec::new();
    for i in 0..6i64 {
        // Distinct times fix the queue order. The 5th fact (in slice 2 of
        // size 3) stalls the embedder.
        let content = if i == 4 {
            format!("k{} slow fact", i + 1)
        } else {
            format!("k{} fact {i}", i + 1)
        };
        let t = at + Duration::seconds(i);
        facts.push((t, write_fact_at(&storage, &content, t).await));
    }
    let c = consolidator(&storage);

    let stopped = tokio::time::timeout(
        std::time::Duration::from_secs(4),
        c.run_backlog(Utc::now(), budget(3, 1000)),
    )
    .await;
    assert!(stopped.is_err(), "the slow slice must hit the timeout");
    assert_eq!(
        storage.get_consolidation_cursor().await.unwrap(),
        Some(facts[2]),
        "slice 1 (3 facts) is kept; slice 2 is redone next night"
    );
}

/// No new slice starts once the slice stop time has passed; nothing is lost
/// and Phase 4 still runs (one empty run).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_new_slice_starts_after_the_stop_time() {
    let (storage, _dir) = open_storage().await;
    let at = Utc::now() - Duration::minutes(5);
    import(&storage, 6, at).await;
    let c = consolidator(&storage);
    // Leave the cold start behind first so the slice path is taken.
    let first = c
        .run_backlog(Utc::now() - Duration::minutes(10), budget(3, 1000))
        .await
        .expect("night 0");
    assert!(first.drained);
    let parked = storage.get_consolidation_cursor().await.unwrap();

    let run = c
        .run_backlog(
            Utc::now(),
            BacklogBudget {
                slice_size: 3,
                max_seeds: 1000,
                stop_new_slices_at: Some(Instant::now()),
            },
        )
        .await
        .expect("stopped run");
    assert_eq!(run.seeds, 0);
    assert!(!run.drained);
    assert_eq!(run.slices, 1, "one empty run keeps Phase 4 nightly");
    assert_eq!(
        storage.get_consolidation_cursor().await.unwrap(),
        parked,
        "the place does not move when no slice ran"
    );
}

/// A fact saved during the run (after `run_started_at`) is not in this
/// night's slices; it is the first seed of the next night.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fact_saved_during_the_run_waits_for_the_next_night() {
    let (storage, _dir) = open_storage().await;
    let at = Utc::now() - Duration::minutes(5);
    import(&storage, 30, at).await;
    let run_started_at = Utc::now() - Duration::minutes(1);
    let late = write_fact_at(&storage, "k99 saved during the run", Utc::now()).await;
    let c = consolidator(&storage);

    let night1 = c
        .run_backlog(run_started_at, budget(10, 1000))
        .await
        .expect("night 1");
    assert!(night1.drained);
    assert_eq!(night1.seeds, 30, "the late fact is not seeded tonight");

    let night2 = c
        .run_backlog(Utc::now(), budget(10, 1000))
        .await
        .expect("night 2");
    assert_eq!(night2.seeds, 1);
    let cursor = storage.get_consolidation_cursor().await.unwrap();
    assert!(
        cursor.is_some_and(|(t, _)| t > run_started_at),
        "{late} examined"
    );
}

/// The migration carry-over: a vault whose old watermark is W resumes with
/// exactly the facts created at or after W.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_carried_over_watermark_resumes_at_the_same_facts() {
    let (storage, _dir) = open_storage().await;
    let w = Utc::now() - Duration::minutes(10);
    write_fact_at(
        &storage,
        "k1 before the watermark",
        w - Duration::seconds(1),
    )
    .await;
    write_fact_at(&storage, "k2 at the watermark", w).await;
    write_fact_at(&storage, "k3 after the watermark", w + Duration::seconds(1)).await;
    storage.set_consolidation_cursor((w, nil())).await.unwrap();

    let run = consolidator(&storage)
        .run_backlog(Utc::now(), budget(25, 1000))
        .await
        .expect("run");
    assert_eq!(run.seeds, 2, "the fact at W and the one after it");
}

/// Cross-corpus: a slice seed still clusters with an OLD fact outside the
/// slice, and a fact outside the slice does not seed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slice_seed_still_pairs_with_an_old_fact_outside_the_slice() {
    let (storage, _dir) = open_storage().await;
    let boundary = Boundary::new("personal").expect("boundary");
    let old = Utc::now() - Duration::days(30);
    let old_dup = write_fact_at(&storage, "k7 the user lives in Porto", old).await;
    let new_dup = write_fact_at(&storage, "k7 Porto is home", Utc::now()).await;
    let _other_a = write_fact_at(&storage, "k9 the user plays chess", Utc::now()).await;
    let other_b = write_fact_at(&storage, "k9 chess is a hobby", Utc::now()).await;
    drain(&storage).await;

    let clusters = find_candidate_clusters_scoped(
        &storage,
        &KeyedEmbedder,
        &boundary,
        0.84,
        &SeedScope::Only(BTreeSet::from([new_dup])),
    )
    .await
    .expect("clusters");

    assert_eq!(
        clusters.len(),
        1,
        "only the slice seed's pair: {clusters:?}"
    );
    let mut members = clusters[0].member_row_ids.clone();
    members.sort();
    let mut expected = vec![old_dup, new_dup];
    expected.sort();
    assert_eq!(members, expected);
    assert!(
        !members.contains(&other_b),
        "a fact outside the slice does not seed"
    );
}

/// Enrichment stops at its own deadline and reports it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enrichment_stops_at_its_deadline() {
    let (storage, _dir) = open_storage().await;
    import(&storage, 3, Utc::now() - Duration::minutes(5)).await;

    let report = consolidator(&storage)
        .enrich_facts_until(Some(Instant::now()))
        .await
        .expect("enrich");
    assert!(report.stopped_at_deadline);
    assert_eq!(report.facts_enriched + report.facts_failed, 0);
}
