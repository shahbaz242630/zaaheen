//! Import sources (ADR-125). Step 1: the pasted answer of another AI.
//! Step 2 (ADR-126): files of AI coding tools, rendered as paste text.

pub mod dates;
pub mod files;
pub mod flags;
pub mod health;
pub mod paste;

pub use flags::Flag;
pub use paste::{parse, Candidate, PasteError, MAX_FACT_CHARS, MAX_LINES, MAX_PASTE_BYTES};
