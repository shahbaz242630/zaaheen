//! Import sources (ADR-125). Step 1: the pasted answer of another AI.

pub mod dates;
pub mod flags;
pub mod health;
pub mod paste;

pub use flags::Flag;
pub use paste::{parse, Candidate, PasteError, MAX_FACT_CHARS, MAX_LINES, MAX_PASTE_BYTES};
