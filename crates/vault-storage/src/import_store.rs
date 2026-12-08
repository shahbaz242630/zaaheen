//! Import batches and fingerprints (ADR-125, migration 0012).
//!
//! The keeper records one batch per import and one fingerprint per saved
//! fact. A fingerprint is a 32-byte hash of the fact's canonical saved text,
//! computed by the caller; this module only stores and looks them up. The
//! rows live in the SQLCipher metadata database (encrypted at rest).
//!
//! A fingerprint whose memory is gone for good (deleted and no longer in
//! Recently deleted) is removed by [`tx_sweep_orphan_import_items`], which the
//! permanent-delete paths call in their own transaction (ADR-SEC-058).

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use rusqlite::{params, OptionalExtension, Transaction};
use tracing::instrument;

use vault_core::{MemoryId, VaultError, VaultResult};

use crate::StorageBackend;

/// Most batches [`StorageBackend::list_import_batches`] returns.
pub const MAX_IMPORT_BATCHES_LISTED: usize = 50;

/// One import, as the "Your imports" list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportBatch {
    /// The batch id (a UUID string).
    pub id: String,
    /// Where it came from, as the user picked it (`chatgpt`, `claude`, ...).
    pub source_kind: String,
    /// The area the facts were saved into.
    pub boundary: String,
    /// When the import started.
    pub created_at: DateTime<Utc>,
    /// Facts saved.
    pub added: u32,
    /// Facts skipped (duplicates, refused).
    pub skipped: u32,
    /// When the user undid it, if they did.
    pub undone_at: Option<DateTime<Utc>>,
}

fn stamp(t: DateTime<Utc>) -> String {
    t.to_rfc3339()
}

fn parse_stamp(s: &str, what: &str) -> VaultResult<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| VaultError::Storage(format!("decode {what}: {e}")))
}

/// Delete every fingerprint whose memory is gone for good: not in
/// `memories` and not in `recently_deleted`. Called inside the permanent
/// delete paths' own transactions.
pub(crate) fn tx_sweep_orphan_import_items(tx: &Transaction<'_>) -> VaultResult<usize> {
    tx.execute(
        "DELETE FROM import_items
          WHERE memory_id NOT IN (SELECT id FROM memories)
            AND memory_id NOT IN (SELECT memory_id FROM recently_deleted)",
        [],
    )
    .map_err(|e| VaultError::Storage(format!("sweep import fingerprints: {e}")))
}

impl StorageBackend {
    /// Start an import batch.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a write failure or a duplicate id.
    #[instrument(skip(self))]
    pub async fn create_import_batch(
        &self,
        id: &str,
        source_kind: &str,
        boundary: &str,
        created_at: DateTime<Utc>,
    ) -> VaultResult<()> {
        let (id, source_kind, boundary) = (
            id.to_string(),
            source_kind.to_string(),
            boundary.to_string(),
        );
        self.metadata()
            .with_conn_blocking(move |conn| {
                conn.execute(
                    "INSERT INTO import_batches (id, source_kind, boundary, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id, source_kind, boundary, stamp(created_at)],
                )
                .map(|_| ())
                .map_err(|e| VaultError::Storage(format!("create import batch: {e}")))
            })
            .await
    }

    /// The batch, if it exists.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a read or decode failure.
    #[instrument(skip(self))]
    pub async fn import_batch(&self, id: &str) -> VaultResult<Option<ImportBatch>> {
        let id = id.to_string();
        let rows = self
            .metadata()
            .with_conn_blocking(move |conn| {
                conn.query_row(
                    "SELECT id, source_kind, boundary, created_at, added, skipped, undone_at
                       FROM import_batches WHERE id = ?1",
                    params![id],
                    raw_batch,
                )
                .optional()
                .map_err(|e| VaultError::Storage(format!("read import batch: {e}")))
            })
            .await?;
        rows.map(decode_batch).transpose()
    }

    /// Add to a batch's counts (each save chunk reports its own).
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a write failure; `NotFound` for an unknown
    /// batch.
    #[instrument(skip(self))]
    pub async fn add_to_import_batch(&self, id: &str, added: u32, skipped: u32) -> VaultResult<()> {
        let id = id.to_string();
        let n = self
            .metadata()
            .with_conn_blocking(move |conn| {
                conn.execute(
                    "UPDATE import_batches SET added = added + ?2, skipped = skipped + ?3
                      WHERE id = ?1",
                    params![id, added, skipped],
                )
                .map_err(|e| VaultError::Storage(format!("update import batch: {e}")))
            })
            .await?;
        if n == 0 {
            return Err(VaultError::NotFound("import batch".into()));
        }
        Ok(())
    }

    /// Mark a batch undone.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a write failure; `NotFound` for an unknown
    /// batch.
    #[instrument(skip(self))]
    pub async fn mark_import_batch_undone(&self, id: &str, at: DateTime<Utc>) -> VaultResult<()> {
        let id = id.to_string();
        let n = self
            .metadata()
            .with_conn_blocking(move |conn| {
                conn.execute(
                    "UPDATE import_batches SET undone_at = ?2 WHERE id = ?1",
                    params![id, stamp(at)],
                )
                .map_err(|e| VaultError::Storage(format!("mark import batch undone: {e}")))
            })
            .await?;
        if n == 0 {
            return Err(VaultError::NotFound("import batch".into()));
        }
        Ok(())
    }

    /// The newest batches first, at most [`MAX_IMPORT_BATCHES_LISTED`].
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a read or decode failure.
    #[instrument(skip(self))]
    pub async fn list_import_batches(&self) -> VaultResult<Vec<ImportBatch>> {
        let rows = self
            .metadata()
            .with_conn_blocking(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, source_kind, boundary, created_at, added, skipped, undone_at
                           FROM import_batches ORDER BY created_at DESC, id DESC LIMIT ?1",
                    )
                    .map_err(|e| VaultError::Storage(format!("prepare import batches: {e}")))?;
                let rows = stmt
                    .query_map(params![MAX_IMPORT_BATCHES_LISTED as i64], raw_batch)
                    .map_err(|e| VaultError::Storage(format!("list import batches: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| VaultError::Storage(format!("read import batch row: {e}")))
            })
            .await?;
        rows.into_iter().map(decode_batch).collect()
    }

    /// Record the fingerprint of a saved fact. A fingerprint already present
    /// is left as it is (the first import that saved it keeps it) and
    /// `false` is returned.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a write failure.
    #[instrument(skip(self, fingerprint))]
    pub async fn record_import_item(
        &self,
        fingerprint: [u8; 32],
        batch_id: &str,
        memory_id: MemoryId,
    ) -> VaultResult<bool> {
        let batch_id = batch_id.to_string();
        let n = self
            .metadata()
            .with_conn_blocking(move |conn| {
                conn.execute(
                    "INSERT OR IGNORE INTO import_items (fingerprint, batch_id, memory_id, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        fingerprint.to_vec(),
                        batch_id,
                        memory_id.to_string(),
                        stamp(Utc::now())
                    ],
                )
                .map_err(|e| VaultError::Storage(format!("record import item: {e}")))
            })
            .await?;
        Ok(n == 1)
    }

    /// Which of `fingerprints` are already recorded.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a read failure.
    #[instrument(skip(self, fingerprints), fields(n = fingerprints.len()))]
    pub async fn known_import_fingerprints(
        &self,
        fingerprints: Vec<[u8; 32]>,
    ) -> VaultResult<HashSet<[u8; 32]>> {
        self.metadata()
            .with_conn_blocking(move |conn| {
                let mut stmt = conn
                    .prepare("SELECT 1 FROM import_items WHERE fingerprint = ?1")
                    .map_err(|e| VaultError::Storage(format!("prepare fingerprint lookup: {e}")))?;
                let mut known = HashSet::new();
                for fp in fingerprints {
                    let hit = stmt
                        .exists(params![fp.to_vec()])
                        .map_err(|e| VaultError::Storage(format!("fingerprint lookup: {e}")))?;
                    if hit {
                        known.insert(fp);
                    }
                }
                Ok(known)
            })
            .await
    }

    /// Remove the fingerprints of these memories (undo of an import: the
    /// facts may be imported again).
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a write failure.
    #[instrument(skip(self, memory_ids), fields(n = memory_ids.len()))]
    pub async fn forget_import_items(&self, memory_ids: Vec<MemoryId>) -> VaultResult<usize> {
        self.metadata()
            .with_transaction(move |tx| {
                let mut n = 0;
                for id in memory_ids {
                    n += tx
                        .execute(
                            "DELETE FROM import_items WHERE memory_id = ?1",
                            params![id.to_string()],
                        )
                        .map_err(|e| VaultError::Storage(format!("forget import item: {e}")))?;
                }
                Ok(n)
            })
            .await
    }

    /// The memory ids a batch recorded fingerprints for, including memories
    /// already moved to Recently deleted (so a retried undo can finish).
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a read failure or an unparseable id.
    #[instrument(skip(self))]
    pub async fn import_item_memory_ids(&self, batch_id: &str) -> VaultResult<Vec<MemoryId>> {
        let batch_id = batch_id.to_string();
        let raw: Vec<String> = self
            .metadata()
            .with_conn_blocking(move |conn| {
                let mut stmt = conn
                    .prepare("SELECT memory_id FROM import_items WHERE batch_id = ?1")
                    .map_err(|e| VaultError::Storage(format!("prepare batch items: {e}")))?;
                let rows = stmt
                    .query_map(params![batch_id], |r| r.get::<_, String>(0))
                    .map_err(|e| VaultError::Storage(format!("list batch items: {e}")))?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(|e| VaultError::Storage(format!("read batch item: {e}")))
            })
            .await?;
        raw.iter()
            .map(|s| {
                s.parse::<MemoryId>()
                    .map_err(|e| VaultError::Storage(format!("decode batch item id: {e}")))
            })
            .collect()
    }

    /// The number of fingerprints recorded for a batch.
    ///
    /// # Errors
    ///
    /// [`VaultError::Storage`] on a read failure.
    #[instrument(skip(self))]
    pub async fn import_item_count(&self, batch_id: &str) -> VaultResult<usize> {
        let batch_id = batch_id.to_string();
        self.metadata()
            .with_conn_blocking(move |conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM import_items WHERE batch_id = ?1",
                    params![batch_id],
                    |r| r.get::<_, i64>(0),
                )
                .map(|n| usize::try_from(n).unwrap_or(0))
                .map_err(|e| VaultError::Storage(format!("count import items: {e}")))
            })
            .await
    }
}

type RawBatch = (String, String, String, String, i64, i64, Option<String>);

fn raw_batch(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawBatch> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

fn decode_batch(raw: RawBatch) -> VaultResult<ImportBatch> {
    let (id, source_kind, boundary, created_at, added, skipped, undone_at) = raw;
    Ok(ImportBatch {
        id,
        source_kind,
        boundary,
        created_at: parse_stamp(&created_at, "import batch time")?,
        added: u32::try_from(added).unwrap_or(0),
        skipped: u32::try_from(skipped).unwrap_or(0),
        undone_at: undone_at
            .map(|s| parse_stamp(&s, "import batch undo time"))
            .transpose()?,
    })
}

#[cfg(test)]
#[path = "import_store_tests.rs"]
mod tests;
