//! Import step 1, the keeper side (ADR-125, ADR-SEC-058;
//! `notes/import-feature/IMPORT-STEP1-DESIGN.md`).
//!
//! The desktop sends the text the user pasted; the keeper parses it
//! ([`vault_connectors::import::paste`]), applies the save normalization,
//! sorts every line into a review lane, and later saves what the user kept,
//! records one fingerprint per saved fact, and can undo a whole import.
//! The pasted text is never logged and never written anywhere but the saved
//! memories themselves (all in SQLCipher).

pub mod check;
pub mod save;
pub mod undo;

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use vault_core::{Memory, VaultResult};
use vault_storage::{MemoryFilter, StorageBackend};

/// Files of AI coding tools turned into import lines (ADR-126 D-4),
/// re-exported for the desktop's reader so it needs no dependency of its own.
pub use vault_connectors::import::files;
/// The largest paste accepted (re-exported for the desktop).
pub use vault_connectors::import::MAX_PASTE_BYTES;

/// Where an import may say it came from (stored as `source_kind`).
/// `coding_tools`: the files of AI coding tools (ADR-126 D-2).
pub const SOURCE_KINDS: &[&str] = &[
    "chatgpt",
    "claude",
    "gemini",
    "copilot",
    "other",
    "coding_tools",
];
/// `source_agent` of every imported memory.
pub const IMPORT_SOURCE_AGENT: &str = "import";
/// Most texts one "similar" call takes.
pub const MAX_SIMILAR_ITEMS: usize = 25;
/// Most facts one save call takes.
pub const MAX_SAVE_ITEMS: usize = 50;
/// Cosine similarity at or above which a line is "similar to something you
/// have" (the deterministic-dedup cosine floor, `phases/dedup.rs`).
pub const SIMILAR_THRESHOLD: f32 = 0.93;
/// Neighbours fetched per "similar" lookup before dropping retired ones.
const SIMILAR_NEIGHBOURS: usize = 10;

/// Comparison form of a saved text: joiners and hidden characters dropped
/// (s137: facts saved before joiners were kept still match), lowercase,
/// whitespace collapsed, trailing punctuation dropped. Applied to the
/// NORMALIZED text, so "I like tea" and "The user likes tea." meet.
#[must_use]
pub fn canonical(normalized: &str) -> String {
    vault_connectors::import::flags::flag_view(normalized)
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['.', '!', '?', ';', ',', ':'])
        .trim_end()
        .to_string()
}

/// The fingerprint of a saved text (ADR-125 D-7): blake3 of its canonical
/// form. Plain, not keyed: the table lives in SQLCipher and a fingerprint is
/// removed when its memory is gone for good (ADR-SEC-058).
#[must_use]
pub fn fingerprint(normalized: &str) -> [u8; 32] {
    *blake3::hash(canonical(normalized).as_bytes()).as_bytes()
}

/// `valid_from` of a dated line (D-6): midday UTC of that date, never later
/// than `now` (so "today" cannot beat something typed this morning).
#[must_use]
pub fn dated_valid_from(date: NaiveDate, now: DateTime<Utc>) -> DateTime<Utc> {
    let midday = Utc.from_utc_datetime(&date.and_time(NaiveTime::MIN)) + Duration::hours(12);
    midday.min(now)
}

/// `valid_from` of an undated line (D-6): one second before the oldest of
/// the vault's active facts, the import's dated lines and `now`, so an
/// undated import line never overrules anything.
#[must_use]
pub fn undated_valid_from(
    oldest_active: Option<DateTime<Utc>>,
    oldest_dated_line: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let base = [oldest_active, oldest_dated_line]
        .into_iter()
        .flatten()
        .fold(now, DateTime::min);
    base - Duration::seconds(1)
}

/// Every memory that counts for "already in your memory": active or
/// archived, not superseded, not retired.
pub(crate) async fn known_facts(storage: &StorageBackend) -> VaultResult<Vec<Memory>> {
    Ok(storage
        .list_memories(
            MemoryFilter {
                include_archived: true,
                ..MemoryFilter::default()
            },
            None,
        )
        .await?
        .into_iter()
        .filter(|m| m.valid_until.is_none())
        .collect())
}

/// The oldest `valid_from` among `facts`.
pub(crate) fn oldest_valid_from(facts: &[Memory]) -> Option<DateTime<Utc>> {
    facts.iter().map(|m| m.valid_from).min()
}

/// Today's date in UTC (the parser clamps later dates to it).
pub(crate) fn today(now: DateTime<Utc>) -> NaiveDate {
    now.date_naive()
}

/// A short, content-free name for an error (for the log): a `VaultError`'s
/// own text can carry what it was about, so it is never logged here.
pub(crate) fn error_kind(e: &vault_core::VaultError) -> &'static str {
    use vault_core::VaultError;
    match e {
        VaultError::InvalidInput(_) => "invalid_input",
        VaultError::Storage(_) => "storage",
        VaultError::NotFound(_) => "not_found",
        VaultError::Embedding(_) => "embedding",
        _ => "other",
    }
}

/// The neighbours fetched per similar lookup (crate-visible for `check`).
pub(crate) const fn similar_neighbours() -> usize {
    SIMILAR_NEIGHBOURS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap()
    }

    #[test]
    fn canonical_meets_reworded_punctuation_and_case() {
        assert_eq!(canonical("The user likes tea."), "the user likes tea");
        assert_eq!(canonical("the  user LIKES tea!"), "the user likes tea");
        assert_eq!(
            fingerprint("The user likes tea."),
            fingerprint("the user likes tea")
        );
        assert_ne!(
            fingerprint("The user likes tea."),
            fingerprint("The user likes coffee.")
        );
    }

    #[test]
    fn canonical_ignores_joiners_so_older_imports_still_match() {
        // Before s137 every joiner was stripped at save; the same fact
        // pasted now keeps its ZWNJ and must still be "imported before".
        let kept =
            "The user's name is \u{0645}\u{06CC}\u{200C}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645}";
        let old = "The user's name is \u{0645}\u{06CC}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645}";
        assert_eq!(fingerprint(kept), fingerprint(old));
        assert_eq!(canonical("Likes\u{200F} tea"), canonical("Likes tea"));
    }

    #[test]
    fn a_dated_line_is_midday_but_never_after_now() {
        let d = NaiveDate::from_ymd_opt(2025, 3, 14).unwrap();
        assert_eq!(dated_valid_from(d, at(2026, 1, 1, 0)), at(2025, 3, 14, 12));
        // Today, saved at 09:00: clamped to now.
        let today = NaiveDate::from_ymd_opt(2026, 12, 8).unwrap();
        assert_eq!(
            dated_valid_from(today, at(2026, 12, 8, 9)),
            at(2026, 12, 8, 9)
        );
    }

    #[test]
    fn an_undated_line_is_older_than_everything() {
        let now = at(2026, 12, 8, 9);
        // Empty vault, no dated lines: just before now.
        assert_eq!(
            undated_valid_from(None, None, now),
            now - Duration::seconds(1)
        );
        // Empty vault, a dated line in the same paste: before that line.
        let dated = at(2024, 6, 1, 12);
        assert_eq!(
            undated_valid_from(None, Some(dated), now),
            dated - Duration::seconds(1)
        );
        // A full vault older than the paste's dates: before the vault.
        let oldest = at(2020, 1, 1, 0);
        assert_eq!(
            undated_valid_from(Some(oldest), Some(dated), now),
            oldest - Duration::seconds(1)
        );
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod import_tests;
