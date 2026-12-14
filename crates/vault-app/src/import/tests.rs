//! Import step 1, keeper side (ADR-125 D-6..D-12, ADR-SEC-058).

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, TimeZone, Utc};
use tempfile::TempDir;
use vault_core::{Boundary, Memory, MemoryId, MemoryType, NewMemory, VaultResult};
use vault_embedding::{EmbeddingProvider, EMBEDDING_DIM};
use vault_mcp::Adapter;
use vault_retrieval::{RetrievalQuery, RetrievedMemory, Retriever, StructuredReadPipeline};
use vault_storage::{
    MemoryFilter, MetadataStore, RetryWorker, SqlCipherKey, StepResult, StorageBackend,
};

use super::check::{check, similar, Lane};
use super::save::{save, SaveItem, SkipReason};
use super::undo::{list, undo};
use crate::VaultAdapter;

const TEST_AT_REST_KEY: [u8; 32] = [0x2a; 32];

struct NoRetriever;

#[async_trait]
impl Retriever for NoRetriever {
    async fn retrieve(&self, _q: RetrievalQuery) -> VaultResult<Vec<RetrievedMemory>> {
        Ok(Vec::new())
    }
}

struct NoReports;

#[async_trait]
impl vault_retrieval::ReportLoader for NoReports {
    async fn load(&self, _: &Boundary) -> VaultResult<Option<vault_retrieval::LoadedReport>> {
        Ok(None)
    }
}

/// The last word (letters only) picks the basis vector: "The user likes
/// chess." and "The user plays chess" are identical vectors; facts ending
/// in different words are orthogonal.
struct LastWordEmbedder;

#[async_trait]
impl EmbeddingProvider for LastWordEmbedder {
    async fn embed(&self, text: &str) -> VaultResult<Vec<f32>> {
        let last: String = text
            .split_whitespace()
            .last()
            .unwrap_or("")
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect::<String>()
            .to_lowercase();
        let idx = last.bytes().map(usize::from).sum::<usize>() % EMBEDDING_DIM;
        let mut v = vec![0.0_f32; EMBEDDING_DIM];
        v[idx] = 1.0;
        Ok(v)
    }
}

struct Fixture {
    _tmp: TempDir,
    adapter: VaultAdapter,
}

impl Fixture {
    fn storage(&self) -> &StorageBackend {
        self.adapter.storage()
    }
}

async fn fixture() -> Fixture {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("vault.db");
    let key = SqlCipherKey::new("vault-app-import-test-key");
    let storage = StorageBackend::open_with_at_rest_key(
        &db,
        &tmp.path().join("lance"),
        &tmp.path().join("graph.duckdb"),
        key.clone(),
        EMBEDDING_DIM,
        &TEST_AT_REST_KEY,
    )
    .await
    .unwrap();
    let metadata = MetadataStore::open(&db, key).await.unwrap();
    let pipeline = StructuredReadPipeline::new(Arc::new(NoRetriever), Arc::new(NoReports));
    let adapter = VaultAdapter::new(
        Arc::new(NoRetriever),
        pipeline,
        Arc::new(LastWordEmbedder),
        storage,
        metadata,
        Arc::new(vault_retrieval::KeywordIndex::new().unwrap()),
    );
    adapter
        .create_boundary(&Boundary::new("personal").unwrap(), None)
        .await
        .unwrap();
    Fixture { _tmp: tmp, adapter }
}

async fn typed(f: &Fixture, content: &str, valid_from: Option<chrono::DateTime<Utc>>) -> MemoryId {
    f.adapter
        .write(NewMemory {
            content: content.into(),
            memory_type: MemoryType::Semantic,
            boundary: Boundary::new("personal").unwrap(),
            source_agent: Some("vault-tauri".into()),
            confidence: 0.9,
            valid_from,
            valid_until: None,
            metadata: serde_json::json!({}),
        })
        .await
        .unwrap()
}

async fn drain(f: &Fixture) {
    let mut worker = RetryWorker::new(f.storage().clone());
    let at = Utc::now() + Duration::seconds(60);
    for _ in 0..200 {
        match worker.step_at(at).await.unwrap() {
            StepResult::Idle => return,
            StepResult::SucceededEntry { .. } => {}
            other => panic!("unexpected drain step: {other:?}"),
        }
    }
    panic!("drain did not finish");
}

async fn all(f: &Fixture) -> Vec<Memory> {
    f.storage()
        .list_memories(
            MemoryFilter {
                include_superseded: true,
                include_archived: true,
                ..MemoryFilter::default()
            },
            None,
        )
        .await
        .unwrap()
}

fn item(line_no: usize, text: &str, date: Option<&str>) -> SaveItem {
    SaveItem {
        line_no,
        text: text.into(),
        date: date.map(str::to_string),
    }
}

#[tokio::test]
async fn check_sorts_lines_into_lanes_after_normalization() {
    let f = fixture().await;
    typed(&f, "The user lives in Dubai.", None).await;
    let paste = "```\nThe user lives in Dubai\n[2025-03-14] - Prefers tea\nprefers tea.\n```";
    let answer = check(&f.adapter, paste, Utc::now()).await.unwrap();
    let lanes: Vec<(usize, Lane)> = answer.items.iter().map(|i| (i.line_no, i.lane)).collect();
    assert_eq!(
        lanes,
        vec![(2, Lane::AlreadyKnown), (3, Lane::New), (4, Lane::Repeated)]
    );
    assert_eq!(
        answer.items[1].text, "Prefers tea.",
        "shown as it will be saved"
    );
    assert_eq!(answer.items[1].date.as_deref(), Some("2025-03-14"));
    assert!(
        f.storage().list_import_batches().await.unwrap().is_empty(),
        "a check never writes"
    );
}

#[tokio::test]
async fn save_writes_provenance_dates_and_never_twice() {
    let f = fixture().await;
    let oldest = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
    typed(&f, "The user lives in Dubai.", Some(oldest)).await;
    let now = Utc::now();

    // Dated items first, as the desktop sends them.
    let items = vec![
        item(2, "Prefers tea", Some("2025-03-14")),
        item(3, "Works as a nurse", None),
    ];
    let first = save(&f.adapter, None, "chatgpt", "personal", items.clone(), now)
        .await
        .unwrap();
    assert_eq!(first.added, vec![2, 3]);

    let saved: Vec<Memory> = all(&f)
        .await
        .into_iter()
        .filter(|m| m.source_agent.as_deref() == Some("import"))
        .collect();
    let tea = saved.iter().find(|m| m.content == "Prefers tea.").unwrap();
    let nurse = saved
        .iter()
        .find(|m| m.content == "Works as a nurse.")
        .unwrap();
    assert_eq!(
        tea.valid_from,
        Utc.with_ymd_and_hms(2025, 3, 14, 12, 0, 0).unwrap()
    );
    assert_eq!(
        nurse.valid_from,
        oldest - Duration::seconds(1),
        "undated: older than everything"
    );
    assert!(
        tea.created_at >= now - Duration::seconds(5),
        "created_at is the save time (ADR-123)"
    );
    assert_eq!(tea.metadata["import"]["batch"], first.batch_id.as_str());
    assert_eq!(tea.metadata["import"]["source"], "chatgpt");
    assert_eq!(tea.metadata["import"]["line"], 2);
    assert_eq!(tea.metadata["import"]["date"], "2025-03-14");
    assert!(nurse.metadata["import"]["date"].is_null());

    // The same lines again, in a new import: nothing added.
    let again = save(&f.adapter, None, "chatgpt", "personal", items, now)
        .await
        .unwrap();
    assert!(again.added.is_empty());
    assert!(again
        .skipped
        .iter()
        .all(|s| s.reason == SkipReason::ImportedBefore));

    let batches = list(&f.adapter).await.unwrap();
    assert_eq!(batches.len(), 2);
    assert_eq!(batches.iter().map(|b| b.added).sum::<u32>(), 2);
}

#[tokio::test]
async fn in_an_empty_vault_undated_lines_are_older_than_the_pastes_dated_ones() {
    let f = fixture().await;
    let now = Utc::now();
    let r = save(
        &f.adapter,
        None,
        "claude",
        "personal",
        vec![
            item(1, "Lives in Porto", Some("2024-06-01")),
            item(2, "Likes chess", None),
        ],
        now,
    )
    .await
    .unwrap();
    assert_eq!(r.added.len(), 2);
    let saved = all(&f).await;
    let porto = saved
        .iter()
        .find(|m| m.content == "Lives in Porto.")
        .unwrap();
    let chess = saved.iter().find(|m| m.content == "Likes chess.").unwrap();
    assert!(chess.valid_from < porto.valid_from);
}

#[tokio::test]
async fn bad_items_are_refused_one_by_one_and_bad_requests_whole() {
    let f = fixture().await;
    let now = Utc::now();
    let long = "a".repeat(vault_connectors::import::MAX_FACT_CHARS + 1);
    let r = save(
        &f.adapter,
        None,
        "other",
        "personal",
        vec![
            item(1, "bad\0text", None),
            item(2, &long, None),
            item(3, "Fine fact", Some("14/03/2025")),
            item(4, "Good fact", None),
        ],
        now,
    )
    .await
    .unwrap();
    assert_eq!(r.added, vec![4]);
    let reasons: Vec<SkipReason> = r.skipped.iter().map(|s| s.reason).collect();
    assert_eq!(
        reasons,
        vec![
            SkipReason::Unusable,
            SkipReason::TooLong,
            SkipReason::BadDate
        ]
    );

    let bad_source = save(
        &f.adapter,
        None,
        "elsewhere",
        "personal",
        vec![item(1, "x", None)],
        now,
    )
    .await;
    assert!(bad_source
        .unwrap_err()
        .to_string()
        .contains("import_bad_source"));
    let bad_area = save(
        &f.adapter,
        None,
        "other",
        "nowhere",
        vec![item(1, "x", None)],
        now,
    )
    .await;
    assert!(bad_area
        .unwrap_err()
        .to_string()
        .contains("import_unknown_area"));
    let too_many = (0..=super::MAX_SAVE_ITEMS)
        .map(|n| item(n, "x", None))
        .collect();
    let too_many = save(&f.adapter, None, "other", "personal", too_many, now).await;
    assert!(too_many
        .unwrap_err()
        .to_string()
        .contains("import_too_many_items"));
}

/// A chunk that saved a fact but died before its fingerprint: a retry adds
/// nothing (the canonical check catches it) and undo still finds it.
#[tokio::test]
async fn a_retry_after_a_lost_fingerprint_adds_nothing_and_undo_still_finds_it() {
    let f = fixture().await;
    let now = Utc::now();
    let r = save(
        &f.adapter,
        None,
        "gemini",
        "personal",
        vec![item(1, "Likes jazz", None)],
        now,
    )
    .await
    .unwrap();
    let id = all(&f)
        .await
        .into_iter()
        .find(|m| m.content == "Likes jazz.")
        .unwrap()
        .id;
    f.storage().forget_import_items(vec![id]).await.unwrap();

    let retry = save(
        &f.adapter,
        Some(r.batch_id.clone()),
        "gemini",
        "personal",
        vec![item(1, "Likes jazz", None)],
        now,
    )
    .await
    .unwrap();
    assert!(retry.added.is_empty());
    assert_eq!(retry.skipped[0].reason, SkipReason::AlreadyKnown);

    let undone = undo(&f.adapter, &r.batch_id, now).await.unwrap();
    assert_eq!(undone.removed, 1);
    assert!(all(&f).await.iter().all(|m| m.id != id), "moved to the bin");
}

/// D-12: undo moves the import's facts (edited ones too) to Recently
/// deleted and brings back what only they had retired.
#[tokio::test]
async fn undo_removes_the_batch_and_restores_what_it_alone_retired() {
    let f = fixture().await;
    let old = Utc.with_ymd_and_hms(2021, 1, 1, 0, 0, 0).unwrap();
    let london = typed(&f, "The user lives in London.", Some(old)).await;
    let job = typed(&f, "The user works at Acme.", Some(old)).await;
    let typed_winner = typed(&f, "The user works at Globex.", None).await;
    let now = Utc::now();

    let r = save(
        &f.adapter,
        None,
        "chatgpt",
        "personal",
        vec![
            item(1, "Lives in Dubai", Some("2025-01-01")),
            item(2, "Works at Initech", Some("2025-01-01")),
        ],
        now,
    )
    .await
    .unwrap();
    let saved = all(&f).await;
    let dubai = saved
        .iter()
        .find(|m| m.content == "Lives in Dubai.")
        .unwrap()
        .id;
    let initech = saved
        .iter()
        .find(|m| m.content == "Works at Initech.")
        .unwrap()
        .id;

    // The nightly tidy-up retired London (only by the import) and Acme
    // (by the import AND by a typed fact).
    let s = f.storage();
    s.invalidate_with_winners(london, now, "t".into(), vec![dubai])
        .await
        .unwrap();
    s.invalidate_with_winners(job, now, "t".into(), vec![initech, typed_winner])
        .await
        .unwrap();
    // The user edited one imported fact: still the import's.
    f.adapter
        .update_as(
            dubai,
            NewMemory {
                content: "The user lives in Dubai Marina.".into(),
                memory_type: MemoryType::Semantic,
                boundary: Boundary::new("personal").unwrap(),
                source_agent: Some("vault-tauri".into()),
                confidence: 0.9,
                valid_from: None,
                valid_until: None,
                metadata: serde_json::json!({}),
            },
            vault_storage::BinBy::User,
        )
        .await
        .unwrap();

    let undone = undo(&f.adapter, &r.batch_id, now).await.unwrap();
    assert_eq!((undone.removed, undone.restored), (2, 1));
    let after = all(&f).await;
    assert!(
        after.iter().all(|m| m.id != dubai && m.id != initech),
        "both moved to the bin"
    );
    let london_now = after.iter().find(|m| m.id == london).unwrap();
    assert_eq!(
        london_now.valid_until, None,
        "only the import retired it: back"
    );
    let job_now = after.iter().find(|m| m.id == job).unwrap();
    assert!(
        job_now.valid_until.is_some(),
        "a typed fact also retired it: stays retired"
    );
    assert!(f.adapter.count_recently_deleted().await.unwrap() >= 2);

    assert!(
        undo(&f.adapter, &r.batch_id, now).await.is_err(),
        "undone once"
    );
    assert!(list(&f.adapter).await.unwrap()[0].undone_at.is_some());

    // Undone facts can be imported again.
    let again = save(
        &f.adapter,
        None,
        "chatgpt",
        "personal",
        vec![item(2, "Works at Initech", None)],
        now,
    )
    .await
    .unwrap();
    assert_eq!(again.added, vec![2]);
}

#[tokio::test]
async fn similar_finds_an_active_neighbour_and_ignores_retired_ones() {
    let f = fixture().await;
    let chess = typed(&f, "The user likes chess.", None).await;
    typed(&f, "The user drinks tea.", None).await;
    drain(&f).await;

    let hits = similar(
        &f.adapter,
        "personal",
        vec!["The user plays chess".into(), "Owns a boat".into()],
    )
    .await
    .unwrap();
    assert_eq!(
        hits[0].similar.as_ref().map(|s| s.text.as_str()),
        Some("The user likes chess.")
    );
    assert!(hits[1].similar.is_none());

    f.storage()
        .invalidate(chess, Utc::now(), "t".into())
        .await
        .unwrap();
    let hits = similar(&f.adapter, "personal", vec!["The user plays chess".into()])
        .await
        .unwrap();
    assert!(
        hits[0].similar.is_none(),
        "a retired memory's lingering vector does not count"
    );

    let too_many = (0..=super::MAX_SIMILAR_ITEMS)
        .map(|n| n.to_string())
        .collect();
    assert!(similar(&f.adapter, "personal", too_many).await.is_err());
}

#[tokio::test]
async fn an_empty_first_chunk_makes_no_batch() {
    let f = fixture().await;
    let r = save(&f.adapter, None, "other", "personal", vec![], Utc::now()).await;
    assert!(r.unwrap_err().to_string().contains("import_empty"));
    assert!(list(&f.adapter).await.unwrap().is_empty());
}

/// D-8: two saves of the same chunk at once (a retry, a double click) add
/// each fact once.
#[tokio::test]
async fn two_saves_at_once_add_each_fact_once() {
    let f = fixture().await;
    let lock = tokio::sync::Mutex::new(());
    let now = Utc::now();
    let items = || {
        (1..=10)
            .map(|n| item(n, &format!("Fact number {n}"), None))
            .collect::<Vec<_>>()
    };
    let (a, b) = tokio::join!(
        super::save::save_serialized(&lock, &f.adapter, None, "other", "personal", items(), now),
        super::save::save_serialized(&lock, &f.adapter, None, "other", "personal", items(), now),
    );
    let added = a.unwrap().added.len() + b.unwrap().added.len();
    assert_eq!(added, 10);
    let imported = all(&f)
        .await
        .into_iter()
        .filter(|m| m.source_agent.as_deref() == Some("import"))
        .count();
    assert_eq!(imported, 10, "no duplicates");
}

/// D-6 across chunks: a dated fact after undated ones is refused, so the
/// undated ones can never look newer than it.
#[tokio::test]
async fn a_dated_fact_after_undated_ones_is_refused() {
    let f = fixture().await;
    let now = Utc::now();
    let first = save(
        &f.adapter,
        None,
        "other",
        "personal",
        vec![item(1, "Likes rain", None)],
        now,
    )
    .await
    .unwrap();
    let second = save(
        &f.adapter,
        Some(first.batch_id),
        "other",
        "personal",
        vec![
            item(2, "Lived in Oslo", Some("2010-01-01")),
            item(3, "Likes snow", None),
        ],
        now,
    )
    .await
    .unwrap();
    assert_eq!(second.added, vec![3]);
    assert_eq!(second.skipped[0].reason, SkipReason::DatedAfterUndated);
}

/// D-12: a typed fact the nightly dedup folded into an imported one comes
/// back when the import is undone.
#[tokio::test]
async fn undo_unfolds_a_typed_fact_merged_into_an_imported_one() {
    let f = fixture().await;
    let typed_id = typed(&f, "The user lives in Paris.", None).await;
    let now = Utc::now();
    let r = save(
        &f.adapter,
        None,
        "other",
        "personal",
        vec![item(1, "Lives in Paris, France", Some("2025-01-01"))],
        now,
    )
    .await
    .unwrap();
    let imported_id = all(&f)
        .await
        .into_iter()
        .find(|m| m.content == "Lives in Paris, France.")
        .unwrap()
        .id;
    f.storage()
        .mark_superseded(typed_id, imported_id)
        .await
        .unwrap();

    let undone = undo(&f.adapter, &r.batch_id, now).await.unwrap();
    assert_eq!((undone.removed, undone.restored), (1, 1));
    let back = all(&f)
        .await
        .into_iter()
        .find(|m| m.id == typed_id)
        .unwrap();
    assert_eq!(back.superseded_by, None, "the typed fact is current again");
}

/// An undo interrupted after some facts were binned: the retry finishes
/// (the binned facts' fingerprints are forgotten, so they can be imported
/// again).
#[tokio::test]
async fn an_interrupted_undo_is_finished_by_the_retry() {
    let f = fixture().await;
    let now = Utc::now();
    let r = save(
        &f.adapter,
        None,
        "other",
        "personal",
        vec![item(1, "Likes figs", None), item(2, "Likes dates", None)],
        now,
    )
    .await
    .unwrap();
    let figs = all(&f)
        .await
        .into_iter()
        .find(|m| m.content == "Likes figs.")
        .unwrap()
        .id;
    // The first attempt got as far as binning one fact.
    f.adapter
        .delete_as(figs, vault_storage::BinBy::User)
        .await
        .unwrap();

    let undone = undo(&f.adapter, &r.batch_id, now).await.unwrap();
    assert_eq!(undone.removed, 1, "the one still live");
    let again = save(
        &f.adapter,
        None,
        "other",
        "personal",
        vec![item(1, "Likes figs", None)],
        now,
    )
    .await
    .unwrap();
    assert_eq!(
        again.added,
        vec![1],
        "the binned fact's fingerprint was forgotten"
    );
}

/// ADR-126 D-2, D-5: text rendered from AI coding tools' files goes through
/// the step-1 check and save unchanged, as `coding_tools`, every line
/// undated (older than everything), and undo takes it all back.
#[tokio::test]
async fn coding_tools_lines_round_trip_check_save_undo_undated() {
    use vault_connectors::import::files::{render, FileKind, SourceFile, PREFIX};

    let f = fixture().await;
    let oldest = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
    typed(&f, "The user lives in Dubai.", Some(oldest)).await;
    let source = |kind, group: &str, name: &str, text: &str| SourceFile {
        kind,
        group: group.into(),
        name: name.into(),
        text: text.into(),
    };
    let files = vec![
        source(
            FileKind::AutoMemory,
            "proj",
            "user_city.md",
            "---\ntype: user\n---\nThe user lives in Dubai\n",
        ),
        source(
            FileKind::AutoMemory,
            "proj",
            "feedback_plain.md",
            "---\nmetadata:\n  type: feedback\n---\nPlain English, please.\n\n**Why:** asked.\n",
        ),
        source(
            FileKind::AutoMemory,
            "proj",
            "project_repo.md",
            "---\ntype: project\n---\nThe repo uses Rust.\n",
        ),
        source(
            FileKind::Instructions,
            "claude",
            "CLAUDE.md",
            "# Rules\n\nFor each task:\n- [2024-01-01] - write tests first\n- keep answers short\n\n```\ncargo test\n```\n",
        ),
    ];
    let rendered = render(&files);
    assert_eq!(rendered.lines, 4, "{}", rendered.text);

    let now = Utc::now();
    let answer = check(&f.adapter, &rendered.text, now).await.unwrap();
    assert_eq!(answer.items.len(), 4);
    assert!(
        answer.items.iter().all(|i| i.date.is_none()),
        "file lines are never dated"
    );
    let lanes: Vec<Lane> = answer.items.iter().map(|i| i.lane).collect();
    assert_eq!(
        lanes,
        vec![Lane::New, Lane::New, Lane::New, Lane::AlreadyKnown],
        "instruction file first, then notes by name; the user note is already known"
    );
    let prefix = PREFIX.trim_end();
    assert!(answer.items[0].text.starts_with(prefix));
    assert!(
        answer.items[0].text.contains("[2024-01-01]"),
        "the date stays text"
    );

    let items: Vec<SaveItem> = answer
        .items
        .iter()
        .filter(|i| i.lane == Lane::New)
        .map(|i| item(i.line_no, &i.text, None))
        .collect();
    let saved = save(&f.adapter, None, "coding_tools", "personal", items, now)
        .await
        .unwrap();
    assert_eq!(saved.added.len(), 3);

    let imported: Vec<Memory> = all(&f)
        .await
        .into_iter()
        .filter(|m| m.source_agent.as_deref() == Some("import"))
        .collect();
    assert_eq!(imported.len(), 3);
    for m in &imported {
        assert!(m.content.starts_with(prefix), "{}", m.content);
        assert_eq!(m.valid_from, oldest - Duration::seconds(1), "undated");
        assert_eq!(m.metadata["import"]["source"], "coding_tools");
        assert!(m.metadata["import"]["date"].is_null());
    }
    assert_eq!(
        list(&f.adapter).await.unwrap()[0].source_kind,
        "coding_tools"
    );

    let undone = undo(&f.adapter, &saved.batch_id, now).await.unwrap();
    assert_eq!(undone.removed, 3);
    assert!(all(&f)
        .await
        .iter()
        .all(|m| m.source_agent.as_deref() != Some("import")));
}
