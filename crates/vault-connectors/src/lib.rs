//! `vault-connectors` — bringing memories in from other places, always
//! reviewed by the user before anything is saved.
//!
//! Step 1 (ADR-125, `notes/import-feature/IMPORT-STEP1-DESIGN.md`) is the
//! paste route: the user asks their old AI to list what it remembers and
//! pastes the answer. [`import::paste::parse`] turns that text into candidate
//! facts. It is pure (no I/O, no model, no vault access); the keeper owns
//! normalization, duplicate checks and the save.
//!
//! The OAuth connectors of BRD §5.9 (Gmail, Calendar) are V1.0 and not here
//! yet.

#![forbid(unsafe_code)]

pub mod import;
