-- 0012_import.sql
-- ADR-125 import step 1 (the paste route): batches and per-fact fingerprints.
--
-- import_batches: one row per import, for the "Your imports" list, the report
-- and undo. import_items: one row per saved fact; the fingerprint is a blake3
-- hash of the fact's canonical saved text, so the same paste twice adds
-- nothing even after the nightly tidy-up has reworded the saved fact. Both
-- live in this SQLCipher database (encrypted at rest, no new file).
--
-- A fingerprint row is deleted when its memory is gone for good (no longer in
-- `memories` and no longer in `recently_deleted`): every remaining hash
-- belongs to a memory whose text is in this same encrypted file (ADR-SEC-058,
-- BRD §11.12 "cascading deletes propagate properly").

CREATE TABLE IF NOT EXISTS import_batches (
    id          TEXT    PRIMARY KEY,
    source_kind TEXT    NOT NULL,
    boundary    TEXT    NOT NULL,
    created_at  TEXT    NOT NULL,
    added       INTEGER NOT NULL DEFAULT 0,
    skipped     INTEGER NOT NULL DEFAULT 0,
    undone_at   TEXT
);

CREATE TABLE IF NOT EXISTS import_items (
    fingerprint BLOB PRIMARY KEY,
    batch_id    TEXT NOT NULL,
    memory_id   TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_import_items_batch ON import_items (batch_id);
CREATE INDEX IF NOT EXISTS idx_import_items_memory ON import_items (memory_id);
