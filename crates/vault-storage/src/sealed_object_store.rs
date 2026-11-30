//! At-rest sealed `ObjectStore` for LanceDB — T0.2.0 (BRD §11.5.1).
//!
//! Production wiring of the integration shape Phase 0c spike v2
//! runtime-confirmed (commit `b7f1a5f`, 2026-05-08). Custom URI scheme
//! `vault-sealed://` registered with lance-io 4.0's `ObjectStoreRegistry`
//! routes ALL of Lance's I/O — both write and read paths, on every
//! supported OS — through [`SealedObjectStore`], which AEAD-encrypts
//! payloads on `put_opts` and decrypts on `get_opts` with per-file
//! AAD-binding.
//!
//! ## Why not `WrappingObjectStore` or `ObjectStoreParams.object_store`
//!
//! Spike v1 (lance-io 0.15) tried both. Both are bypassed by lance-io's
//! `LocalObjectReader` fast-path for `file://` URIs — the wrapper's
//! `wrap()` fires on writes but reads go through `std::fs` directly,
//! producing a vacuous "round-trip succeeds" over plaintext-on-disk.
//! Verified empirically; spike v1 preserved as
//! `crates/vault-storage/examples/at_rest_spike.rs.v1_fail_disabled`.
//! Spike v2 (lance-io 4.0) demonstrated that registering a provider for
//! an UNKNOWN URI scheme bypasses the fast-path because there's no
//! fast-path implementation for unknown schemes — empirically confirmed
//! with fire-counters on both flows. **Stage E 2×2 diagnostic also
//! confirmed sealed-path behavior is byte-identical to plain file:// in
//! Lance's `OptimizeStats`** — sealing is transparent to Lance's
//! compaction/prune logic.
//!
//! ## Locked decisions (consumed verbatim from V1 + V2 spikes; ADR-008 amendment text at Phase 0e)
//!
//! - **Cipher (path #1, ADR-008 archive line 681):** dryoc's
//!   DryocStream-as-single-message + `Tag::Final`. Same envelope as
//!   T0.2.9 sync. No new crypto crate. Sealed with dryoc 0.7.2 until
//!   s132; dryoc 2.0.1 since (ADR-SEC-058) — same libsodium secretstream
//!   wire format, pinned by `tests/dryoc_wire_compat.rs` against
//!   envelopes 0.7.2 wrote.
//! - **KDF (K3) — derived by the CALLER, not this module.** The K3
//!   contract is `at_rest_key = blake3::derive_key("vault memory at-rest sealing v1", &master_key)`,
//!   but the canonical production derivation site lives in
//!   [`vault_app::keychain::derive_at_rest_key`] per ADR-040 amendment
//!   ("at_rest_key flows from keychain through AppConfig to migration
//!   consumer"). [`SealedFileStoreProvider`] consumes the
//!   already-derived 32-byte at-rest key directly. Re-deriving here
//!   would silently produce `K3(K3(master_key))` — different keying
//!   material than any other consumer expects, sealed data unreadable
//!   by any clean code path. The K3-once invariant is locked.
//! - **AAD (Finding 2(c)):** `AAD = BLAKE3("vault-at-rest-v1" || file_path_bytes)`.
//!   Per-file binding; replay-attack residual documented (ADR-008
//!   amendment, Phase 0e).
//! - **Sealing shape (iter-3 §3.4):** `version_byte (0x01) ||
//!   granularity_marker (0x00 = per-file) || dryoc_header (24 bytes) ||
//!   ciphertext`. 26-byte framing + 17-byte AEAD tag/tag-byte = 43-byte
//!   total per-file overhead.
//! - **Granularity (iter-3 §3.1):** per-file, V0.2 unconditional.
//!   Revisit at V1.0 if column-projection latency surfaces.
//! - **Sized-input quirk (ADR-008 line 684) — gone in dryoc 2.0:**
//!   0.7.2's `push_to_vec` / `pull_to_vec` needed `&Vec<u8>` for message
//!   and AAD, forcing an extra plaintext copy. 2.0 takes slices and
//!   `Option<&[u8]>` AAD, so the call sites now pass borrowed bytes.
//!
//! ## Multipart writes intentionally `NotSupported`
//!
//! Per-file granularity requires the full plaintext at seal time, which
//! streaming multipart writes don't fit without column-level granularity
//! (deferred to V1.0). Lance falls back to single-shot `put_opts` for
//! the small files we produce in V0.2 — this works in practice; if a
//! future Lance change forces multipart for our access patterns, the
//! granularity decision revisits.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use dryoc::dryocstream::{DryocStream, Header, Key, Pull, Push, Tag};
use futures::stream::{self, BoxStream, StreamExt};
use lance_core::{Error as LanceError, Result as LanceResult};
use lance_io::object_store::providers::ObjectStoreProvider;
use lance_io::object_store::{ObjectStore as LanceObjectStore, ObjectStoreParams};
use object_store::local::LocalFileSystem;
use object_store::path::Path as ObjectPath;
use object_store::{
    Error as ObjectStoreError, GetOptions, GetResult, GetResultPayload, ListResult,
    MultipartUpload, ObjectMeta, ObjectStore, PutMultipartOptions, PutOptions, PutPayload,
    PutResult,
};
use url::Url;
use zeroize::Zeroizing;

// ============================================================
//   Locked sealing-shape constants (iter-3 §3.4)
// ============================================================

/// Sealing-envelope version byte. Locked at iter-3; never changes
/// without an ADR-008 amendment + on-disk migration plan.
pub(crate) const VERSION_BYTE: u8 = 0x01;

/// Granularity marker. `0x00` = per-file granularity (the V0.2 lock).
/// Reserved values for future per-column or per-block granularity.
pub(crate) const GRANULARITY_PER_FILE: u8 = 0x00;

const FRAMING_PREFIX_LEN: usize = 2;
const HEADER_LEN: usize = 24;
const TOTAL_FRAMING_LEN: usize = FRAMING_PREFIX_LEN + HEADER_LEN;

/// AEAD overhead per envelope: 16-byte Poly1305 tag + 1-byte message-tag
/// byte (per ADR-008 archive line 686; verified empirically by V1 spike
/// Stage B with a 5120-byte plaintext producing a 5163-byte sealed
/// envelope = 26 framing + 17 AEAD).
const AEAD_OVERHEAD: usize = 17;

/// Constant per-file overhead between sealed bytes and plaintext bytes.
/// `head` / `list` overrides translate inner sealed sizes back to the
/// unsealed sizes Lance expects.
const SEAL_OVERHEAD: usize = TOTAL_FRAMING_LEN + AEAD_OVERHEAD;

/// Custom URI scheme used to route I/O through [`SealedFileStoreProvider`].
/// **Must be unknown to lance-io's built-in fast-paths** — per spike v1
/// FAIL, any scheme lance-io recognises (`file`, `s3`, `az`, `gs`,
/// `memory`) is intercepted by a built-in provider before reaching our
/// registration. `vault-sealed` was chosen because it has no
/// preexisting meaning to lance-io.
pub const VAULT_SEALED_SCHEME: &str = "vault-sealed";

// ============================================================
//   AAD (K3 derivation lives at vault-app::keychain — see module docs)
// ============================================================

/// Compute per-file AAD per Finding 2(c) lock + ADR-008 amendment v2
/// (T0.2.0 Phase 2 — relative-path semantics):
/// `AAD = BLAKE3("vault-at-rest-v1" || relative_path_within_store)`.
///
/// **Path is RELATIVE to the vault data dir root**, not absolute. The
/// caller ([`SealedObjectStore::aad_for_path`]) strips the store's
/// `base_path` prefix from the absolute `location` before passing it
/// here. Rationale (ADR-008 amendment v2):
/// - Original spec used the absolute path, which broke the migration
///   loop's atomic-rename pattern (`temp_dir → vector_dir` changes
///   every file's absolute path → AAD mismatch on reopen).
/// - Relative-to-store-root preserves the "this file at this position
///   in this vault" binding (within-store position binding) while
///   making AAD invariant to renaming the vault root itself.
/// - Cross-vault file substitution is prevented by per-vault key
///   separation (different keychain entries → different at-rest keys
///   → AEAD authentication fails on substitution regardless of AAD).
///
/// The domain-separator `"vault-at-rest-v1"` is distinct from sync's
/// `"vault-aad-v1"` (ADR-008 archive line 700) — prevents cross-context
/// envelope confusion. No `version_id` binding in V0.2; replay-attack
/// residual documented in the ADR-008 amendment (Phase 0e).
fn compute_aad(relative_path: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"vault-at-rest-v1");
    hasher.update(relative_path.as_bytes());
    *hasher.finalize().as_bytes()
}

// ============================================================
//   Seal / unseal primitives
// ============================================================

/// Seal `plaintext` into the at-rest envelope:
/// `version_byte || granularity_marker || dryoc_header (24) || ciphertext`.
///
/// dryoc 2.0 borrows plaintext and AAD as slices (0.7.2 needed owned
/// `Vec`s, which left an extra unzeroized plaintext copy per seal).
pub(crate) fn seal_file_bytes(plaintext: &[u8], key: &[u8; 32], aad: &[u8; 32]) -> Vec<u8> {
    let dryoc_key: Key = (*key).into();
    let (mut push, header): (DryocStream<Push>, Header) = DryocStream::init_push(&dryoc_key);

    let ciphertext = push
        .push_to_vec(plaintext, Some(aad.as_slice()), Tag::Final)
        .expect("dryoc push_to_vec is infallible for in-memory plaintext");

    let mut sealed = Vec::with_capacity(TOTAL_FRAMING_LEN + ciphertext.len());
    sealed.push(VERSION_BYTE);
    sealed.push(GRANULARITY_PER_FILE);
    sealed.extend_from_slice(<Header as dryoc::types::Bytes>::as_slice(&header));
    sealed.extend_from_slice(&ciphertext);
    sealed
}

/// Unseal envelope. Returns Err on framing mismatch, AEAD authenticity
/// failure (wrong key, tampered ciphertext, wrong AAD), or malformed
/// framing. Error string is bounded; not for end-user display.
pub(crate) fn unseal_file_bytes(
    sealed: &[u8],
    key: &[u8; 32],
    aad: &[u8; 32],
) -> Result<Vec<u8>, String> {
    if sealed.len() < TOTAL_FRAMING_LEN {
        return Err(format!(
            "sealed envelope too short ({} bytes < {} framing)",
            sealed.len(),
            TOTAL_FRAMING_LEN
        ));
    }
    if sealed[0] != VERSION_BYTE {
        return Err(format!("unexpected version_byte: {:#x}", sealed[0]));
    }
    if sealed[1] != GRANULARITY_PER_FILE {
        return Err(format!("unexpected granularity_marker: {:#x}", sealed[1]));
    }

    let header_bytes = &sealed[FRAMING_PREFIX_LEN..FRAMING_PREFIX_LEN + HEADER_LEN];
    let header: Header = header_bytes
        .try_into()
        .map_err(|e: dryoc::Error| format!("header recovery: {e}"))?;

    let ciphertext: &[u8] = &sealed[TOTAL_FRAMING_LEN..];

    let dryoc_key: Key = (*key).into();
    let mut pull: DryocStream<Pull> = DryocStream::init_pull(&dryoc_key, &header);

    let (plaintext, tag) = pull
        .pull_to_vec(ciphertext, Some(aad.as_slice()))
        .map_err(|e| format!("AEAD authentication failed: {e}"))?;

    if tag != Tag::Final {
        return Err(format!("unexpected tag: {tag:?}"));
    }

    Ok(plaintext)
}

// ============================================================
//   Public whole-artifact sealing (ADR-SEC-007)
// ============================================================

/// Seal an arbitrary vault artifact into the SAME at-rest envelope the
/// vector store and the graph snapshot use.
///
/// Added at ADR-SEC-007 for the consolidator REPORT, which was writing
/// **plaintext JSON containing verbatim memory text** to
/// `<vault_root>/reports/<boundary>.report.json` — a direct violation of
/// BRD §11.5.1 ("All data on disk is encrypted. No exceptions.").
///
/// # Why a wrapper rather than a new sealing routine
///
/// SP-5 ("No Cryptographic DIY"). This delegates verbatim to
/// [`seal_file_bytes`] + [`compute_aad`], so the REPORT gets the identical
/// XChaCha20-Poly1305 envelope, the identical framing, and the identical
/// `"vault-at-rest-v1"` domain separator as every other sealed artifact.
/// There is no second crypto path to review or get wrong.
///
/// # Why `relative_path` is the AAD input, and what it buys
///
/// AAD is `BLAKE3("vault-at-rest-v1" || relative_path)` — the artifact's
/// position within the vault. For REPORTs the caller passes
/// `reports/<boundary>.report.sealed`, which means **the boundary name is
/// inside the AAD**. That satisfies BRD §11.3.2 ("AAD includes memory ID
/// and boundary — binds ciphertext to context, prevents swap attacks")
/// for free: renaming `work.report.sealed` over `personal.report.sealed`
/// changes the AAD, so the AEAD authentication fails and the read fails
/// closed rather than serving one boundary's facts under another's name.
///
/// Pass a path RELATIVE to the vault root, with `/` separators, so the
/// binding is invariant to where the vault directory itself lives (same
/// rationale as ADR-008 amendment v2 — see [`compute_aad`]).
#[must_use]
pub fn seal_vault_blob(plaintext: &[u8], key: &[u8; 32], relative_path: &str) -> Vec<u8> {
    seal_file_bytes(plaintext, key, &compute_aad(relative_path))
}

/// Unseal an artifact sealed by [`seal_vault_blob`].
///
/// # Errors
///
/// Returns `Err` on framing mismatch, unknown version byte, or AEAD
/// authentication failure — which covers a wrong key, tampered bytes, AND
/// a `relative_path` that does not match the one used at seal time (the
/// cross-boundary swap case above).
///
/// Callers MUST treat any `Err` as fail-closed (SP-4): surface the
/// artifact as missing or error out, never fall back to reading the
/// bytes as plaintext. The error string is bounded and intended for logs,
/// not end-user display (SP-4 forbids leaking internals to users).
pub fn unseal_vault_blob(
    sealed: &[u8],
    key: &[u8; 32],
    relative_path: &str,
) -> Result<Vec<u8>, String> {
    unseal_file_bytes(sealed, key, &compute_aad(relative_path))
}

// ============================================================
//   URL helpers — vault-sealed:/// scheme construction
// ============================================================

/// Build a `vault-sealed:///<abs-path>` URL from a local directory path.
/// Constructs a `file://` URL via `Url::from_directory_path` (which has
/// well-defined cross-platform percent-encoding) then swaps the scheme.
///
/// Panics if `local_dir` is not absolute (an absolute path is required
/// for `Url::from_directory_path`; callers must canonicalise first).
pub fn make_vault_sealed_uri(local_dir: &std::path::Path) -> String {
    let file_url =
        Url::from_directory_path(local_dir).expect("from_directory_path requires absolute path");
    format!(
        "{VAULT_SEALED_SCHEME}:{}",
        &file_url.as_str()["file:".len()..]
    )
}

/// Translate a `vault-sealed:///<path>` URL back to a local filesystem
/// path by scheme substitution + `Url::to_file_path`.
fn vault_sealed_to_local_path(url: &Url) -> Result<std::path::PathBuf, String> {
    let s = url.as_str();
    let after_scheme = s
        .strip_prefix(&format!("{VAULT_SEALED_SCHEME}:"))
        .ok_or_else(|| format!("not a vault-sealed:// url: {s}"))?;
    let file_str = format!("file:{after_scheme}");
    let file_url = Url::parse(&file_str).map_err(|e| format!("scheme-swap reparse: {e}"))?;
    file_url
        .to_file_path()
        .map_err(|_| format!("to_file_path failed for {file_str}"))
}

// ============================================================
//   SealedObjectStore — wraps any inner ObjectStore
// ============================================================

/// AEAD-sealing wrapper around an inner [`object_store::ObjectStore`].
/// `put_opts` aggregates the payload, seals with per-file AAD, and
/// forwards sealed bytes to the inner store. `get_opts` fetches sealed
/// bytes, unseals, and returns plaintext as a single-chunk
/// `GetResult::Stream`.
///
/// `head` / `list` / `list_with_delimiter` adjust the reported size by
/// the constant 43-byte sealing overhead so Lance sees plaintext-shaped
/// metadata (it expects sizes consistent with what `get_opts` returns).
///
/// `copy` / `copy_if_not_exists` forward to the inner store. Note: a
/// raw byte-copy of a sealed file produces an AAD-mismatched blob at
/// the destination (AAD is bound to the source path); reads from the
/// destination will fail closed. Memory Vault's V0.2 access patterns
/// don't exercise copy on sealed files; if a future code path does,
/// it must unseal-reseal.
///
/// `put_multipart_opts` returns `NotSupported` — per-file granularity
/// requires the full plaintext at seal time.
struct SealedObjectStore {
    inner: Arc<dyn ObjectStore>,
    key: Arc<Zeroizing<[u8; 32]>>,
    /// Path of the vault data dir as an [`ObjectPath`] — strip prefix
    /// applied to every `location` before AAD computation so AAD is
    /// invariant to renaming the vault root (per ADR-008 amendment v2,
    /// T0.2.0 Phase 2). Computed once at provider `new_store` from the
    /// `vault-sealed://` URL Lance hands in. Empty if the URL didn't
    /// resolve to an absolute path (defensive — falls back to absolute
    /// AAD with rename-non-invariant semantics, surfaced loudly via the
    /// `aad_*` unit tests).
    base_path: ObjectPath,
}

impl std::fmt::Debug for SealedObjectStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Per ADR-007: do not emit anything that could leak the key. The
        // key is a `Zeroizing<[u8; 32]>` so the `Debug` derive on it
        // would print bytes — we manually opt out.
        f.debug_struct("SealedObjectStore")
            .field("inner", &self.inner)
            .field("key", &"<redacted>")
            .field("base_path", &self.base_path)
            .finish()
    }
}

impl std::fmt::Display for SealedObjectStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SealedObjectStore({})", self.inner)
    }
}

impl SealedObjectStore {
    /// Compute AAD for `location` after stripping the vault root prefix.
    ///
    /// Per ADR-008 amendment v2 (T0.2.0 Phase 2): AAD is computed over
    /// the relative path within the vault data dir, not the absolute
    /// filesystem path. This makes sealing rename-invariant for the
    /// data dir itself (required by the migration loop's atomic
    /// `temp_dir → vector_dir` swap) while preserving "this file at
    /// this relative position in this vault" binding (defense against
    /// within-vault file substitution).
    ///
    /// Edge cases:
    /// - `base_path` is empty → AAD over full `location` (defensive
    ///   fallback; surfaced by the `aad_*` unit tests).
    /// - `location == base_path` (root file, rare) → AAD over empty
    ///   string.
    /// - `location` not under `base_path` (shouldn't happen — Lance
    ///   wouldn't request a path outside the vault root) → AAD over
    ///   full `location`, NOT rename-invariant; logged via the
    ///   defensive-fallback test.
    fn aad_for_path(&self, location: &ObjectPath) -> [u8; 32] {
        let relative = self.relative_path_str(location);
        compute_aad(relative)
    }

    /// Return the path within the vault root, as a string slice
    /// borrowed from `location`'s underlying string. Pure function —
    /// no allocation. See `aad_for_path` for the path semantics.
    fn relative_path_str<'a>(&self, location: &'a ObjectPath) -> &'a str {
        let location_str = location.as_ref();
        let base_str = self.base_path.as_ref();
        if base_str.is_empty() {
            return location_str;
        }
        if location_str == base_str {
            return "";
        }
        // Strip the base + the path separator that follows it.
        // `ObjectPath` always uses `/` as the separator regardless of OS.
        location_str
            .strip_prefix(base_str)
            .and_then(|s| s.strip_prefix('/'))
            .unwrap_or(location_str)
    }
}

#[async_trait]
impl ObjectStore for SealedObjectStore {
    async fn put_opts(
        &self,
        location: &ObjectPath,
        payload: PutPayload,
        opts: PutOptions,
    ) -> object_store::Result<PutResult> {
        let plaintext: Vec<u8> = payload.iter().flat_map(|b| b.iter().copied()).collect();
        let aad = self.aad_for_path(location);
        let sealed = seal_file_bytes(&plaintext, &self.key, &aad);
        let sealed_payload: PutPayload = sealed.into();
        self.inner.put_opts(location, sealed_payload, opts).await
    }

    async fn put_multipart_opts(
        &self,
        _location: &ObjectPath,
        _opts: PutMultipartOptions,
    ) -> object_store::Result<Box<dyn MultipartUpload>> {
        Err(ObjectStoreError::NotSupported {
            source:
                "SealedObjectStore: put_multipart not implemented (per-file granularity, V0.2 lock)"
                    .into(),
        })
    }

    async fn get_opts(
        &self,
        location: &ObjectPath,
        options: GetOptions,
    ) -> object_store::Result<GetResult> {
        // Always fetch the WHOLE sealed file — per-file granularity
        // requires whole-file decryption. If Lance requested a byte
        // range OR head-only, fetch full body anyway and slice/strip
        // from the unsealed plaintext below. V1.0 mitigation: store
        // unsealed_size in the framing or a sidecar.
        //
        // We force a full-body read from the inner store even when Lance
        // asked for metadata only (`head: true`): we must decrypt the
        // whole envelope to learn the plaintext size, and — load-bearing
        // (ADR-072) — the returned body MUST be as long as the size/range
        // we report. The previous head-only branch streamed an empty body
        // while still reporting `meta.size = plaintext_len`; Lance then
        // sliced the empty body to the declared size and panicked
        // `range end out of bounds: N <= 0` (the T0.3.x 10k-scale
        // tokio-rt-worker crash). See the
        // `get_opts_head_only_body_matches_declared_size_and_range`
        // regression test. A head caller that only reads metadata is
        // unaffected; we simply over-deliver the (already-decrypted) body.
        let mut full_options = options;
        let requested_range = full_options.range.take();
        full_options.head = false;

        let sealed_get = self.inner.get_opts(location, full_options).await?;
        let sealed_meta = sealed_get.meta.clone();
        let sealed_attributes = sealed_get.attributes.clone();
        let sealed_bytes = sealed_get.bytes().await?;

        let aad = self.aad_for_path(location);
        let plaintext = unseal_file_bytes(&sealed_bytes, &self.key, &aad).map_err(|e| {
            ObjectStoreError::Generic {
                store: "SealedObjectStore",
                source: e.into(),
            }
        })?;

        let plaintext_len = plaintext.len();

        let (range, body): (std::ops::Range<u64>, Vec<u8>) = match requested_range {
            None => (0..plaintext_len as u64, plaintext),
            Some(object_store::GetRange::Bounded(r)) => {
                // ADR-072 — the 10k-scale `tokio-rt-worker` panic
                // `range end out of bounds: N <= 0`.
                //
                // Lance's I/O scheduler asks us for a byte range, then slices
                // the returned buffer to the requested length
                // (`bytes_vec[i].slice(start..end)` in lance-io
                // scheduler.rs). If we return FEWER bytes than `r.end`, that
                // slice over-runs the short buffer and panics. This happens
                // under heavy write load at scale: Lance caches a file's size
                // (via our `head` = disk − overhead), then a tail read asks
                // for `begin..cached_size`, but by read time the unsealed
                // content is shorter than the cached size (a transient
                // time-of-check/time-of-use race; data is NOT lost — the
                // cascade write that hit it simply needs a retry).
                //
                // Fix: NEVER hand Lance a short buffer for a bounded range. If
                // we cannot satisfy `r.end`, return a retryable error instead.
                // Lance's get-retry (`do_get_with_outer_retry`, 3×) and our
                // cascade retry-queue both re-fetch with a fresh size and
                // self-heal — no over-slice, no panic. In normal operation
                // `r.end == plaintext_len` exactly, so this guard never fires.
                if r.end as usize > plaintext_len {
                    tracing::warn!(
                        target: "vault_storage::sealed_store",
                        path = %location,
                        requested_end = r.end,
                        plaintext_len,
                        sealed_on_disk_len = sealed_bytes.len(),
                        "sealed get_opts: requested range end exceeds unsealed content \
                         (stale cached size under load); returning retryable error to \
                         avoid Lance over-slice panic (ADR-072)"
                    );
                    return Err(ObjectStoreError::Generic {
                        store: "SealedObjectStore",
                        source: format!(
                            "requested range end {} exceeds unsealed content length {} \
                             (stale cached size; retryable)",
                            r.end, plaintext_len
                        )
                        .into(),
                    });
                }
                let slice = plaintext[r.start as usize..r.end as usize].to_vec();
                (r.start..r.end, slice)
            }
            Some(object_store::GetRange::Offset(o)) => {
                let start = (o as usize).min(plaintext_len);
                let slice = plaintext[start..].to_vec();
                (start as u64..plaintext_len as u64, slice)
            }
            Some(object_store::GetRange::Suffix(suffix)) => {
                let start = plaintext_len.saturating_sub(suffix as usize);
                let slice = plaintext[start..].to_vec();
                (start as u64..plaintext_len as u64, slice)
            }
        };

        // Stream the full unsealed body unconditionally — its length now
        // matches `range` and `meta.size` for every request shape,
        // including `head: true` (ADR-072; see the head-only branch
        // removal above).
        let body_bytes = Bytes::from(body);
        let payload_stream: BoxStream<'static, object_store::Result<Bytes>> =
            stream::once(async move { Ok(body_bytes) }).boxed();

        let unsealed_meta = ObjectMeta {
            location: sealed_meta.location,
            last_modified: sealed_meta.last_modified,
            size: plaintext_len as u64,
            e_tag: sealed_meta.e_tag,
            version: sealed_meta.version,
        };

        Ok(GetResult {
            payload: GetResultPayload::Stream(payload_stream),
            meta: unsealed_meta,
            range,
            attributes: sealed_attributes,
        })
    }

    async fn head(&self, location: &ObjectPath) -> object_store::Result<ObjectMeta> {
        let mut meta = self.inner.head(location).await?;
        meta.size = meta.size.saturating_sub(SEAL_OVERHEAD as u64);
        Ok(meta)
    }

    async fn delete(&self, location: &ObjectPath) -> object_store::Result<()> {
        self.inner.delete(location).await
    }

    fn list(
        &self,
        prefix: Option<&ObjectPath>,
    ) -> BoxStream<'static, object_store::Result<ObjectMeta>> {
        self.inner
            .list(prefix)
            .map(|res| {
                res.map(|mut meta| {
                    meta.size = meta.size.saturating_sub(SEAL_OVERHEAD as u64);
                    meta
                })
            })
            .boxed()
    }

    async fn list_with_delimiter(
        &self,
        prefix: Option<&ObjectPath>,
    ) -> object_store::Result<ListResult> {
        let mut result = self.inner.list_with_delimiter(prefix).await?;
        for meta in &mut result.objects {
            meta.size = meta.size.saturating_sub(SEAL_OVERHEAD as u64);
        }
        Ok(result)
    }

    async fn copy(&self, from: &ObjectPath, to: &ObjectPath) -> object_store::Result<()> {
        // AAD-binding caveat documented at struct-level. Memory Vault
        // V0.2 access patterns don't exercise this path through Lance.
        self.inner.copy(from, to).await
    }

    async fn copy_if_not_exists(
        &self,
        from: &ObjectPath,
        to: &ObjectPath,
    ) -> object_store::Result<()> {
        self.inner.copy_if_not_exists(from, to).await
    }
}

// ============================================================
//   SealedFileStoreProvider — registered for vault-sealed:// scheme
// ============================================================

/// `lance_io::object_store::providers::ObjectStoreProvider` impl that
/// returns a [`SealedObjectStore`] over `LocalFileSystem` for any
/// `vault-sealed://<abs-path>` URL.
///
/// Constructed once at [`crate::vector_store::LanceVectorStore::open_with_at_rest_key`]
/// and registered in an [`lance_io::object_store::providers::ObjectStoreRegistry`]
/// passed to a [`lancedb::Session`]. Lance calls `new_store` lazily
/// on first I/O, then reuses the returned `ObjectStore` for the
/// lifetime of the connection.
pub struct SealedFileStoreProvider {
    key: Arc<Zeroizing<[u8; 32]>>,
}

impl std::fmt::Debug for SealedFileStoreProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // ADR-007: never leak the key via Debug.
        f.debug_struct("SealedFileStoreProvider")
            .field("key", &"<redacted>")
            .finish()
    }
}

impl SealedFileStoreProvider {
    /// Build a provider holding `at_rest_key` (the K3-derived key, NOT
    /// the user's master key). The key is wrapped in [`zeroize::Zeroizing`]
    /// inside an `Arc` so it zeroes on drop and is cheap to share with
    /// the [`SealedObjectStore`] instances `new_store` returns.
    pub fn new(at_rest_key: Zeroizing<[u8; 32]>) -> Self {
        Self {
            key: Arc::new(at_rest_key),
        }
    }
}

#[async_trait]
impl ObjectStoreProvider for SealedFileStoreProvider {
    async fn new_store(
        &self,
        base_path: Url,
        _params: &ObjectStoreParams,
    ) -> LanceResult<LanceObjectStore> {
        let local: Arc<dyn ObjectStore> = Arc::new(LocalFileSystem::new());

        // Compute the vault root as an ObjectPath so AAD can be made
        // relative to it (ADR-008 amendment v2, T0.2.0 Phase 2 — see
        // `compute_aad` doc + `SealedObjectStore::aad_for_path`).
        // Empty fallback is defensive; the `aad_*` unit tests pin both
        // the strip path and the empty-base fallback.
        let base_object_path = vault_sealed_to_local_path(&base_path)
            .ok()
            .and_then(|p| ObjectPath::from_absolute_path(&p).ok())
            .unwrap_or_else(|| ObjectPath::from(""));

        let sealed: Arc<dyn ObjectStore> = Arc::new(SealedObjectStore {
            inner: local,
            key: self.key.clone(),
            base_path: base_object_path,
        });

        // 9-param `new` constructor — defaults mirror lance-io 4.0
        // FileStoreProvider's body (verified 2026-05-08 by source-read
        // of lance-io 4.0.0/src/object_store/providers/local.rs).
        Ok(LanceObjectStore::new(
            sealed, base_path, /* block_size                     */ None,
            /* wrapper                        */ None,
            /* use_constant_size_upload_parts */ false,
            /* list_is_lexically_ordered      */ false,
            /* io_parallelism                 */ 8,
            /* download_retry_count           */ 3,
            /* storage_options                */ None,
        ))
    }

    fn extract_path(&self, url: &Url) -> LanceResult<ObjectPath> {
        // Default impl uses `url.to_file_path()` which fails on
        // vault-sealed:// (only known to file/ftp). Mirror
        // FileStoreProvider's body but scheme-substitute first.
        let local = vault_sealed_to_local_path(url)
            .map_err(|e| LanceError::invalid_input(format!("vault-sealed scheme-swap: {e}")))?;
        ObjectPath::from_absolute_path(&local).map_err(|e| {
            LanceError::invalid_input(format!(
                "Path::from_absolute_path({}): {e}",
                local.display()
            ))
        })
    }

    fn calculate_object_store_prefix(
        &self,
        _url: &Url,
        _storage_options: Option<&HashMap<String, String>>,
    ) -> LanceResult<String> {
        // Mirror FileStoreProvider — return the scheme name as the prefix.
        Ok(VAULT_SEALED_SCHEME.to_string())
    }
}

// ============================================================
//   AAD relative-path tests (ADR-008 amendment v2, T0.2.0 Phase 2)
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    use tempfile::TempDir;

    /// Build a sealed store backed by a real `LocalFileSystem` rooted at
    /// `tmp` (so writes land in the tempdir, not the CWD). `base_path` is
    /// empty — round-trip AAD is computed identically on put + get within
    /// the same store, so the empty base is fine for these I/O tests.
    fn make_io_store(tmp: &TempDir) -> SealedObjectStore {
        let inner: Arc<dyn ObjectStore> =
            Arc::new(LocalFileSystem::new_with_prefix(tmp.path()).expect("local fs prefix"));
        SealedObjectStore {
            inner,
            key: Arc::new(Zeroizing::new([0xcd_u8; 32])),
            base_path: ObjectPath::from(""),
        }
    }

    /// Regression for the T0.3.x 10k-scale `tokio-rt-worker` panic
    /// `range end out of bounds: N <= 0` (ADR-072).
    ///
    /// Lance reads a small metadata/manifest file with `head: true`, then
    /// slices the result to the size the response declares. The previous
    /// `get_opts` head-only branch streamed an EMPTY body while still
    /// reporting `meta.size = plaintext_len` and `range = 0..plaintext_len`.
    /// Lance slices the empty body to the declared size → `Bytes` panics
    /// `range end out of bounds: <plaintext_len> <= 0`. Surfaced only at
    /// 10k because the head-then-read pattern fires for file types that
    /// appear once the table has thousands of fragments.
    ///
    /// Invariant pinned here: the streamed body length MUST equal both the
    /// declared `meta.size` and the `range` span. A head request may report
    /// the true size (that's its point), but it must not under-deliver the
    /// body it claims.
    #[tokio::test]
    async fn get_opts_head_only_body_matches_declared_size_and_range() {
        let tmp = TempDir::new().unwrap();
        let store = make_io_store(&tmp);

        // Distinctive length, mirroring a small Lance manifest — the kind
        // read via head at scale (the live panic cited 2385 bytes).
        let plaintext = vec![0x42_u8; 2385];
        let location = ObjectPath::from("memories.lance/_versions/1.manifest");
        store
            .put_opts(&location, plaintext.clone().into(), PutOptions::default())
            .await
            .expect("seal + write");

        let result = store
            .get_opts(
                &location,
                GetOptions {
                    head: true,
                    ..Default::default()
                },
            )
            .await
            .expect("head get_opts");

        let declared_size = result.meta.size;
        let range = result.range.clone();
        let body = result.bytes().await.expect("collect body");

        assert_eq!(
            declared_size,
            plaintext.len() as u64,
            "head must report the true unsealed size"
        );
        assert_eq!(
            body.len(),
            declared_size as usize,
            "streamed body length must match the declared size — a 0-length \
             body with a non-zero declared size is the 10k-scale panic \
             (Lance slices the body to the declared size → range end OOB)"
        );
        assert_eq!(
            (range.end - range.start) as usize,
            body.len(),
            "range span must match the streamed body length"
        );
        assert_eq!(&body[..], &plaintext[..], "round-trip plaintext intact");
    }

    /// ADR-072 — the real fix for the 10k `range end out of bounds: N <= 0`
    /// panic. A bounded range whose `end` exceeds the unsealed content MUST
    /// return a (retryable) error, NOT a short buffer.
    ///
    /// At scale, Lance caches a file's size then issues a tail read for
    /// `begin..cached_size`; under heavy write load the unsealed content can be
    /// momentarily shorter than that cached size (a transient TOCTOU race). If
    /// we answered with a short buffer, Lance's scheduler would slice it to the
    /// requested length and panic. Returning an error routes Lance into its
    /// get-retry (3×) + our cascade retry-queue, which self-heal — data is
    /// never lost. This test reproduces the precondition DETERMINISTICALLY (ask
    /// for more bytes than exist), so it pins the fix without a flaky 40-min
    /// scale run. The in-bounds half guards against over-correction.
    #[tokio::test]
    async fn get_opts_bounded_range_beyond_content_errors_not_short_read() {
        let tmp = TempDir::new().unwrap();
        let store = make_io_store(&tmp);

        let plaintext = vec![0x37_u8; 100];
        let location = ObjectPath::from("memories.lance/data/frag.lance");
        store
            .put_opts(&location, plaintext.clone().into(), PutOptions::default())
            .await
            .expect("seal + write");

        // Ask for 0..500 when only 100 bytes exist (mirrors a stale cached size).
        let result = store
            .get_opts(
                &location,
                GetOptions {
                    range: Some(object_store::GetRange::Bounded(0..500)),
                    ..Default::default()
                },
            )
            .await;
        assert!(
            result.is_err(),
            "a bounded range beyond the content MUST error (retryable), never return a short \
             buffer — the short buffer is what Lance over-slices into the 10k panic (ADR-072)"
        );

        // Over-correction guard: an in-bounds bounded range still returns
        // exactly the requested slice.
        let ok = store
            .get_opts(
                &location,
                GetOptions {
                    range: Some(object_store::GetRange::Bounded(10..60)),
                    ..Default::default()
                },
            )
            .await
            .expect("in-bounds bounded range must succeed");
        let body = ok.bytes().await.expect("collect body");
        assert_eq!(
            body.len(),
            50,
            "in-bounds bounded range returns exactly end-start bytes"
        );
        assert_eq!(&body[..], &plaintext[10..60], "in-bounds slice is correct");
    }

    fn make_store(base: ObjectPath) -> SealedObjectStore {
        SealedObjectStore {
            inner: Arc::new(LocalFileSystem::new()),
            key: Arc::new(Zeroizing::new([0xab_u8; 32])),
            base_path: base,
        }
    }

    /// Same physical file at the SAME relative position under two
    /// different absolute base paths MUST yield equal AAD. This is the
    /// rename-invariance property that ADR-008 amendment v2 introduces
    /// to unblock the migration loop's atomic `temp_dir → vector_dir`
    /// swap pattern.
    #[test]
    fn aad_is_equal_for_same_relative_path_under_different_bases() {
        let store_a = make_store(ObjectPath::from("dir_a/vault"));
        let store_b = make_store(ObjectPath::from("dir_b/vault"));

        let loc_a = ObjectPath::from("dir_a/vault/memories.lance/data/abc.lance");
        let loc_b = ObjectPath::from("dir_b/vault/memories.lance/data/abc.lance");

        let aad_a = store_a.aad_for_path(&loc_a);
        let aad_b = store_b.aad_for_path(&loc_b);

        assert_eq!(
            aad_a, aad_b,
            "AAD must be equal for same relative position under different absolute bases — \
             rename-invariance per ADR-008 amendment v2 (T0.2.0 Phase 2). If this fails, \
             base_path stripping is broken and the migration loop's atomic-rename pattern \
             would break sealing."
        );
    }

    /// Two files at distinct relative paths under the same vault root
    /// MUST yield distinct AADs — preserves within-vault position
    /// binding. ADR-008 amendment v2 changes the path semantics from
    /// absolute to relative-to-root, but does NOT remove the per-
    /// position binding (defense against within-vault file
    /// substitution attacks).
    #[test]
    fn aad_differs_for_distinct_relative_paths_within_same_store() {
        let store = make_store(ObjectPath::from("vault"));

        let foo = ObjectPath::from("vault/memories.lance/data/foo.lance");
        let bar = ObjectPath::from("vault/memories.lance/data/bar.lance");

        let aad_foo = store.aad_for_path(&foo);
        let aad_bar = store.aad_for_path(&bar);

        assert_ne!(
            aad_foo, aad_bar,
            "AAD must differ for distinct relative paths within the same store — \
             within-vault position binding per ADR-008 amendment v2 must be preserved. \
             If this fails, an attacker with disk write access could swap sealed files \
             within a vault without AEAD detection."
        );
    }

    /// `relative_path_str` returns "" for the root file, the bare
    /// component for direct children, and the full sub-path for nested
    /// children. Pin the exact strings so a future refactor cannot
    /// silently change AAD inputs.
    #[test]
    fn relative_path_str_strips_base_prefix_correctly() {
        let store = make_store(ObjectPath::from("dir_a/vault"));
        assert_eq!(
            store.relative_path_str(&ObjectPath::from("dir_a/vault")),
            ""
        );
        assert_eq!(
            store.relative_path_str(&ObjectPath::from("dir_a/vault/foo.lance")),
            "foo.lance"
        );
        assert_eq!(
            store.relative_path_str(&ObjectPath::from(
                "dir_a/vault/memories.lance/data/abc.lance"
            )),
            "memories.lance/data/abc.lance"
        );
    }

    /// Defensive fallback: `location` not under `base_path` (shouldn't
    /// happen in normal Lance flows — Lance only requests paths inside
    /// the vault root) → return the full location string. AAD won't be
    /// rename-invariant for that file, but the file isn't part of the
    /// vault anyway. Pin the fallback shape so a future refactor can't
    /// silently swap to a panic / empty-string / etc.
    #[test]
    fn relative_path_str_falls_back_to_full_when_location_outside_base() {
        let store = make_store(ObjectPath::from("dir_a/vault"));
        let loc = ObjectPath::from("dir_other/somefile.lance");
        assert_eq!(store.relative_path_str(&loc), "dir_other/somefile.lance");
    }

    /// Empty `base_path` (defensive fallback if `vault_sealed_to_local_path`
    /// fails at `new_store` time) → AAD over the full location. Pin
    /// this so the fallback path can't silently change.
    #[test]
    fn relative_path_str_with_empty_base_returns_full_location() {
        let store = make_store(ObjectPath::from(""));
        let loc = ObjectPath::from("dir_a/vault/foo.lance");
        assert_eq!(store.relative_path_str(&loc), "dir_a/vault/foo.lance");
    }
}
