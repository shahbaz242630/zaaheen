//! "Check it": turn a paste into review lanes (ADR-125 D-3, D-4, D-7), and
//! the chunked "similar to something you have" lookup.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde::Serialize;
use vault_connectors::import::{parse, Flag, PasteError};
use vault_core::{Boundary, MemoryId, VaultError, VaultResult};

use super::{
    canonical, dated_valid_from, fingerprint, known_facts, oldest_valid_from, similar_neighbours,
    today, undated_valid_from, MAX_SIMILAR_ITEMS, SIMILAR_THRESHOLD,
};
use crate::normalization::normalize_for_canonical_save;
use crate::VaultAdapter;

/// Which review lane a line lands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    /// Not in the vault yet.
    New,
    /// Its saved text is already a memory.
    AlreadyKnown,
    /// An earlier import saved it (even if since reworded).
    ImportedBefore,
    /// The same fact appeared earlier in this paste.
    Repeated,
}

/// One line of the review.
#[derive(Debug, Clone, Serialize)]
pub struct CheckItem {
    /// Line in the paste.
    pub line_no: usize,
    /// The fact as it will be saved (after the save normalization).
    pub text: String,
    /// The date the old AI gave (`YYYY-MM-DD`), if any.
    pub date: Option<String>,
    /// Why it needs its own decision.
    pub flags: Vec<Flag>,
    /// Which lane it belongs to.
    pub lane: Lane,
}

/// The answer to "Check it".
#[derive(Debug, Clone, Serialize)]
pub struct CheckAnswer {
    /// Every usable line, in paste order.
    pub items: Vec<CheckItem>,
    /// The `valid_from` undated lines would get if saved now (RFC 3339).
    pub undated_valid_from: String,
}

/// Why a check was refused as a whole (stable codes for the desktop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckRefusal {
    /// Over the paste size limit.
    TooLarge,
    /// Over the line limit.
    TooManyLines,
    /// Nothing usable in the paste.
    Empty,
}

impl CheckRefusal {
    /// The stable code the desktop maps to a plain sentence.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "import_too_large",
            Self::TooManyLines => "import_too_many_lines",
            Self::Empty => "import_empty",
        }
    }
}

/// Parse, normalize and sort a paste into lanes. Never writes.
///
/// # Errors
///
/// `Err(Ok(refusal))` for a paste refused as a whole; `Err(Err(e))` for a
/// storage failure.
pub async fn check(
    adapter: &VaultAdapter,
    text: &str,
    now: DateTime<Utc>,
) -> Result<CheckAnswer, Result<CheckRefusal, VaultError>> {
    let candidates = parse(text, today(now)).map_err(|e| {
        Ok(match e {
            PasteError::TooLarge { .. } => CheckRefusal::TooLarge,
            PasteError::TooManyLines { .. } => CheckRefusal::TooManyLines,
        })
    })?;

    let storage = adapter.storage();
    let facts = known_facts(storage).await.map_err(Err)?;
    let known: HashSet<String> = facts.iter().map(|m| canonical(&m.content)).collect();

    let mut normalized: Vec<(usize, String, Option<chrono::NaiveDate>, Vec<Flag>)> = Vec::new();
    for c in candidates {
        // A line that normalizes to nothing is not a fact.
        let Ok(text) = normalize_for_canonical_save(&c.text) else {
            continue;
        };
        normalized.push((c.line_no, text, c.date, c.flags));
    }
    if normalized.is_empty() {
        return Err(Ok(CheckRefusal::Empty));
    }

    let fps: Vec<[u8; 32]> = normalized
        .iter()
        .map(|(_, t, _, _)| fingerprint(t))
        .collect();
    let imported = storage
        .known_import_fingerprints(fps.clone())
        .await
        .map_err(Err)?;

    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(normalized.len());
    let mut oldest_dated: Option<DateTime<Utc>> = None;
    for ((line_no, text, date, flags), fp) in normalized.into_iter().zip(fps) {
        let canon = canonical(&text);
        let lane = if !seen.insert(canon.clone()) {
            Lane::Repeated
        } else if imported.contains(&fp) {
            Lane::ImportedBefore
        } else if known.contains(&canon) {
            Lane::AlreadyKnown
        } else {
            Lane::New
        };
        if let Some(d) = date {
            let vf = dated_valid_from(d, now);
            oldest_dated = Some(oldest_dated.map_or(vf, |o| o.min(vf)));
        }
        items.push(CheckItem {
            line_no,
            text,
            date: date.map(|d| d.format("%Y-%m-%d").to_string()),
            flags,
            lane,
        });
    }

    let undated = undated_valid_from(oldest_valid_from(&facts), oldest_dated, now);
    Ok(CheckAnswer {
        items,
        undated_valid_from: undated.to_rfc3339(),
    })
}

/// The nearest existing memory for one line, when it is similar enough.
#[derive(Debug, Clone, Serialize)]
pub struct SimilarItem {
    /// Index in the request.
    pub index: usize,
    /// The existing memory (id and text), or none.
    pub similar: Option<SimilarMemory>,
}

/// An existing memory a line resembles.
#[derive(Debug, Clone, Serialize)]
pub struct SimilarMemory {
    /// Its id.
    pub memory_id: String,
    /// Its text (the desktop can already read every memory).
    pub text: String,
}

/// For each text (at most [`MAX_SIMILAR_ITEMS`]), the nearest ACTIVE memory
/// in `boundary` with cosine similarity ≥ [`SIMILAR_THRESHOLD`].
///
/// # Errors
///
/// [`VaultError::InvalidInput`] for too many texts or a bad boundary;
/// storage and embedding errors otherwise.
pub async fn similar(
    adapter: &VaultAdapter,
    boundary: &str,
    texts: Vec<String>,
) -> VaultResult<Vec<SimilarItem>> {
    if texts.len() > MAX_SIMILAR_ITEMS {
        return Err(VaultError::InvalidInput("import_too_many_items".into()));
    }
    let boundary = Boundary::new(boundary)?;
    let storage = adapter.storage();
    let active: HashMap<MemoryId, String> = known_facts(storage)
        .await?
        .into_iter()
        .filter(|m| m.boundary == boundary && !m.is_archived())
        .map(|m| (m.id, m.content))
        .collect();

    let mut out = Vec::with_capacity(texts.len());
    for (index, text) in texts.into_iter().enumerate() {
        let Ok(normalized) = normalize_for_canonical_save(&text) else {
            out.push(SimilarItem {
                index,
                similar: None,
            });
            continue;
        };
        let embedding = adapter.embedding().embed(&normalized).await?;
        let hits = storage
            .vector_store()
            .search(
                &embedding,
                similar_neighbours(),
                std::slice::from_ref(&boundary),
            )
            .await?;
        // Distances are cosine distances; superseded and retired vectors
        // linger in the index, so only active facts count.
        let best = hits
            .into_iter()
            .filter(|(id, distance)| active.contains_key(id) && 1.0 - distance >= SIMILAR_THRESHOLD)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        out.push(SimilarItem {
            index,
            similar: best.and_then(|(id, _)| {
                active.get(&id).map(|text| SimilarMemory {
                    memory_id: id.to_string(),
                    text: text.clone(),
                })
            }),
        });
    }
    Ok(out)
}
