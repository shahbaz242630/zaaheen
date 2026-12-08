//! Import batches and fingerprints (ADR-125, ADR-SEC-058).

use super::*;

use tempfile::TempDir;

use vault_core::{Boundary, Memory, MemoryType, NewMemory};

use crate::key::SqlCipherKey;
use crate::BinBy;

const DIM: usize = 4;
const TEST_AT_REST_KEY: [u8; 32] = [0x1e; 32];

async fn backend() -> (TempDir, StorageBackend) {
    let tmp = TempDir::new().unwrap();
    let backend = StorageBackend::open_with_at_rest_key(
        &tmp.path().join("vault.db"),
        &tmp.path().join("lance"),
        &tmp.path().join("graph.duckdb"),
        SqlCipherKey::new("import-store-test-key"),
        DIM,
        &TEST_AT_REST_KEY,
    )
    .await
    .unwrap();
    (tmp, backend)
}

async fn saved(backend: &StorageBackend, content: &str) -> Memory {
    let m = Memory::try_new(NewMemory {
        content: content.into(),
        memory_type: MemoryType::Semantic,
        boundary: Boundary::new("personal").unwrap(),
        source_agent: Some("import".into()),
        confidence: 0.9,
        valid_from: None,
        valid_until: None,
        metadata: serde_json::json!({}),
    })
    .unwrap();
    backend.write_memory(&m, &[0.5; DIM]).await.unwrap();
    m
}

fn fp(n: u8) -> [u8; 32] {
    [n; 32]
}

#[tokio::test]
async fn batches_round_trip_newest_first() {
    let (_tmp, b) = backend().await;
    let t1 = Utc::now() - chrono::Duration::minutes(2);
    let t2 = Utc::now();
    b.create_import_batch("b1", "chatgpt", "personal", t1)
        .await
        .unwrap();
    b.create_import_batch("b2", "claude", "work", t2)
        .await
        .unwrap();
    b.add_to_import_batch("b2", 5, 2).await.unwrap();
    b.add_to_import_batch("b2", 1, 0).await.unwrap();

    let list = b.list_import_batches().await.unwrap();
    assert_eq!(
        list.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
        ["b2", "b1"]
    );
    assert_eq!((list[0].added, list[0].skipped), (6, 2));
    assert_eq!(list[0].source_kind, "claude");
    assert_eq!(list[0].boundary, "work");
    assert_eq!(list[0].undone_at, None);

    b.mark_import_batch_undone("b1", t2).await.unwrap();
    assert_eq!(
        b.import_batch("b1").await.unwrap().unwrap().undone_at,
        Some(t2)
    );
    assert!(b.import_batch("nope").await.unwrap().is_none());
    assert!(b.add_to_import_batch("nope", 1, 0).await.is_err());
}

#[tokio::test]
async fn fingerprints_are_recorded_once_and_looked_up() {
    let (_tmp, b) = backend().await;
    b.create_import_batch("b1", "chatgpt", "personal", Utc::now())
        .await
        .unwrap();
    let m = saved(&b, "The user likes tea.").await;

    assert!(b.record_import_item(fp(1), "b1", m.id).await.unwrap());
    assert!(
        !b.record_import_item(fp(1), "b1", m.id).await.unwrap(),
        "first one wins"
    );
    let known = b
        .known_import_fingerprints(vec![fp(1), fp(2)])
        .await
        .unwrap();
    assert_eq!(known, HashSet::from([fp(1)]));
    assert_eq!(b.import_item_count("b1").await.unwrap(), 1);

    assert_eq!(b.forget_import_items(vec![m.id]).await.unwrap(), 1);
    assert!(b
        .known_import_fingerprints(vec![fp(1)])
        .await
        .unwrap()
        .is_empty());
}

/// ADR-SEC-058: a fingerprint lives exactly as long as its memory can still
/// come back. In Recently deleted it stays (a restore keeps "imported
/// before"); once the bin entry is erased, it goes.
#[tokio::test]
async fn a_fingerprint_goes_when_its_memory_is_gone_for_good() {
    let (_tmp, b) = backend().await;
    b.create_import_batch("b1", "chatgpt", "personal", Utc::now())
        .await
        .unwrap();
    let binned = saved(&b, "The user has condition X.").await;
    let erased_now = saved(&b, "The user likes chess.").await;
    let kept = saved(&b, "The user likes tea.").await;
    for (n, m) in [(1, &binned), (2, &erased_now), (3, &kept)] {
        b.record_import_item(fp(n), "b1", m.id).await.unwrap();
    }

    // Moved to the bin: still restorable, fingerprint kept.
    b.move_to_recently_deleted(&binned.id, BinBy::User)
        .await
        .unwrap();
    assert_eq!(b.import_item_count("b1").await.unwrap(), 3);

    // Deleted with no bin copy: gone at once.
    b.delete_memory(&erased_now.id).await.unwrap();
    assert_eq!(b.import_item_count("b1").await.unwrap(), 2);

    // The bin emptied: the binned fact is gone for good, so is its hash.
    b.empty_recently_deleted().await.unwrap();
    let known = b
        .known_import_fingerprints(vec![fp(1), fp(2), fp(3)])
        .await
        .unwrap();
    assert_eq!(
        known,
        HashSet::from([fp(3)]),
        "only the live memory's hash remains"
    );
}

/// The 30-day purge sweeps too.
#[tokio::test]
async fn the_thirty_day_purge_sweeps_fingerprints() {
    let (_tmp, b) = backend().await;
    b.create_import_batch("b1", "chatgpt", "personal", Utc::now())
        .await
        .unwrap();
    let m = saved(&b, "The user likes tea.").await;
    b.record_import_item(fp(9), "b1", m.id).await.unwrap();
    b.move_to_recently_deleted(&m.id, BinBy::User)
        .await
        .unwrap();

    b.purge_recently_deleted(Utc::now() + chrono::Duration::days(31))
        .await
        .unwrap();
    assert!(b
        .known_import_fingerprints(vec![fp(9)])
        .await
        .unwrap()
        .is_empty());
}

/// ADR-125 D-12: a retired fact records its winners; releasing them one by
/// one keeps it retired until none is left, then brings it back. A fact
/// retired without winners is never revived.
#[tokio::test]
async fn retirement_records_winners_and_can_be_released() {
    let (_tmp, b) = backend().await;
    let old = saved(&b, "The user lives in London.").await;
    let w1 = saved(&b, "The user lives in Dubai.").await;
    let w2 = saved(&b, "The user moved to Dubai.").await;
    let now = Utc::now();

    b.invalidate_with_winners(old.id, now, "test".into(), vec![w1.id])
        .await
        .unwrap();
    b.invalidate_with_winners(old.id, now, "test".into(), vec![w1.id, w2.id])
        .await
        .unwrap();
    let got = b.metadata().get_memory(&old.id).await.unwrap().unwrap();
    assert_eq!(got.valid_until, Some(now));
    assert_eq!(
        got.metadata[crate::RETIRED_BY_KEY],
        serde_json::json!([w1.id.to_string(), w2.id.to_string()]),
        "each winner once"
    );

    // Releasing one winner: still retired by the other.
    assert!(!b
        .release_retirement(old.id, vec![w1.id], "undo import".into())
        .await
        .unwrap());
    let still = b.metadata().get_memory(&old.id).await.unwrap().unwrap();
    assert_eq!(still.valid_until, Some(now));
    assert_eq!(
        still.metadata[crate::RETIRED_BY_KEY],
        serde_json::json!([w2.id.to_string()])
    );

    // Releasing the last one brings it back and drops the record.
    assert!(b
        .release_retirement(old.id, vec![w2.id], "undo import".into())
        .await
        .unwrap());
    let back = b.metadata().get_memory(&old.id).await.unwrap().unwrap();
    assert_eq!(back.valid_until, None);
    assert!(back.metadata.get(crate::RETIRED_BY_KEY).is_none());
    assert!(
        !b.release_retirement(old.id, vec![w2.id], "again".into())
            .await
            .unwrap(),
        "not retired: no-op"
    );

    // Retired without winners (plain invalidate): never revived.
    b.invalidate(w2.id, now, "test".into()).await.unwrap();
    let w2_back = b.metadata().get_memory(&w2.id).await.unwrap().unwrap();
    assert!(w2_back.metadata.get(crate::RETIRED_BY_KEY).is_none());
    assert!(!b
        .release_retirement(w2.id, vec![w1.id], "undo import".into())
        .await
        .unwrap());
    let w2_after = b.metadata().get_memory(&w2.id).await.unwrap().unwrap();
    assert_eq!(
        w2_after.valid_until,
        Some(now),
        "a retirement with no winners stays"
    );
}
