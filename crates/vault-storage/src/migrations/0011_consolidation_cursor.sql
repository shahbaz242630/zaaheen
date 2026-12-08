-- 0011_consolidation_cursor.sql
-- ADR-123: the nightly tidy-up works through a big backlog in slices.
--
-- Adds a saved place in the queue to the consolidation_state singleton:
-- (cursor_created_at, cursor_id) means "every fact up to and including this
-- (created_at, id), oldest first, has been examined". A pair, not a time
-- alone, because an import can give many facts the same created_at; the id
-- breaks the tie so a slice boundary can fall between them.
--
-- The cursor is saved after EVERY finished slice, so a run that times out
-- keeps the work of the slices it finished (the old watermark moved only on a
-- fully successful run, so a backlog bigger than one night never moved it).
--
-- Carry-over: an existing watermark W becomes (W, nil uuid). "Strictly after
-- (W, nil)" selects exactly the facts the old `created_at >= W` selected,
-- because every real id sorts above the nil uuid. A NULL watermark stays a
-- NULL cursor (cold start).

ALTER TABLE consolidation_state ADD COLUMN cursor_created_at TEXT;
ALTER TABLE consolidation_state ADD COLUMN cursor_id TEXT;

UPDATE consolidation_state
   SET cursor_created_at = last_run_started_at,
       cursor_id = '00000000-0000-0000-0000-000000000000'
 WHERE id = 1 AND last_run_started_at IS NOT NULL;
