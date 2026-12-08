//! Import step 1: "Bring your memory from another AI" (ADR-125,
//! ADR-SEC-058; `notes/import-feature/IMPORT-STEP1-DESIGN.md`).
//!
//! Every command asks the guard (gated like `add_memory`: trial and paid
//! alike, a lapsed plan blocks it), checks its sizes before anything leaves
//! this process (BRD §11.12 "all IPC commands validated"), and forwards to
//! the keeper, which parses, checks and saves. The pasted text is never
//! logged and never stored here.

use serde_json::{json, Value};
use tauri::State;

use crate::guard::{Entitled, Entitlement};
use crate::link::{decoded, KeeperLink, Kind};
// Decoded at the IPC boundary (BRD §11.12): a malformed item is refused
// here, before anything is forwarded or logged.
use vault_app::import::save::SaveItem;

/// The largest paste the keeper takes (BRD §11.7.1).
pub const MAX_PASTE_BYTES: usize = vault_app::import::MAX_PASTE_BYTES;
/// Most lines per "similar" call.
pub const MAX_SIMILAR_ITEMS: usize = vault_app::import::MAX_SIMILAR_ITEMS;
/// Most facts per save call.
pub const MAX_SAVE_ITEMS: usize = vault_app::import::MAX_SAVE_ITEMS;

/// The stable code the window shows as "That is too much to check at once".
const ERR_TOO_LARGE: &str = "import_too_large";
/// The stable code for a request with too many items.
const ERR_TOO_MANY: &str = "import_too_many_items";

/// `import_check`: the review lanes for a paste.
pub async fn import_check_inner(
    link: &KeeperLink,
    _entitled: &Entitled,
    text: String,
) -> Result<Value, String> {
    if text.len() > MAX_PASTE_BYTES {
        return Err(ERR_TOO_LARGE.to_string());
    }
    let answer = link
        .call("admin_import_check", json!({ "text": text }), Kind::Read)
        .await?;
    decoded(&answer)
}

#[tauri::command]
pub async fn import_check(
    link: State<'_, KeeperLink>,
    entitlement: State<'_, Entitlement>,
    text: String,
) -> Result<Value, String> {
    let entitled = entitlement.require().await?;
    import_check_inner(link.inner(), &entitled, text).await
}

/// `import_similar`: the nearest existing memory for up to 25 lines.
pub async fn import_similar_inner(
    link: &KeeperLink,
    _entitled: &Entitled,
    boundary: String,
    texts: Vec<String>,
) -> Result<Value, String> {
    if texts.len() > MAX_SIMILAR_ITEMS
        || texts.iter().map(String::len).sum::<usize>() > MAX_PASTE_BYTES
    {
        return Err(ERR_TOO_MANY.to_string());
    }
    let answer = link
        .call(
            "admin_import_similar",
            json!({ "boundary": boundary, "texts": texts }),
            Kind::Read,
        )
        .await?;
    decoded(&answer)
}

#[tauri::command]
pub async fn import_similar(
    link: State<'_, KeeperLink>,
    entitlement: State<'_, Entitlement>,
    boundary: String,
    texts: Vec<String>,
) -> Result<Value, String> {
    let entitled = entitlement.require().await?;
    import_similar_inner(link.inner(), &entitled, boundary, texts).await
}

/// `import_save`: save one chunk (dated items first). The first chunk has
/// no batch id; the answer carries the new one for the next chunks.
pub async fn import_save_inner(
    link: &KeeperLink,
    _entitled: &Entitled,
    batch_id: Option<String>,
    source_kind: String,
    boundary: String,
    items: Vec<SaveItem>,
) -> Result<Value, String> {
    let size: usize = items.iter().map(|i| i.text.len() + 32).sum();
    if items.len() > MAX_SAVE_ITEMS || size > MAX_PASTE_BYTES {
        return Err(ERR_TOO_MANY.to_string());
    }
    let answer = link
        .call(
            "admin_import_save",
            json!({
                "batch_id": batch_id,
                "source_kind": source_kind,
                "boundary": boundary,
                "items": items,
            }),
            Kind::Write,
        )
        .await?;
    decoded(&answer)
}

#[tauri::command]
pub async fn import_save(
    link: State<'_, KeeperLink>,
    entitlement: State<'_, Entitlement>,
    batch_id: Option<String>,
    source_kind: String,
    boundary: String,
    items: Vec<SaveItem>,
) -> Result<Value, String> {
    let entitled = entitlement.require().await?;
    import_save_inner(
        link.inner(),
        &entitled,
        batch_id,
        source_kind,
        boundary,
        items,
    )
    .await
}

/// `import_undo`: undo a whole import into Recently deleted.
pub async fn import_undo_inner(
    link: &KeeperLink,
    _entitled: &Entitled,
    batch_id: String,
) -> Result<Value, String> {
    let answer = link
        .call(
            "admin_import_undo",
            json!({ "batch_id": batch_id }),
            Kind::Write,
        )
        .await?;
    decoded(&answer)
}

#[tauri::command]
pub async fn import_undo(
    link: State<'_, KeeperLink>,
    entitlement: State<'_, Entitlement>,
    batch_id: String,
) -> Result<Value, String> {
    let entitled = entitlement.require().await?;
    import_undo_inner(link.inner(), &entitled, batch_id).await
}

/// `import_list`: the imports, newest first.
pub async fn import_list_inner(link: &KeeperLink, _entitled: &Entitled) -> Result<Value, String> {
    let answer = link
        .call("admin_import_list", json!({}), Kind::Read)
        .await?;
    decoded(&answer)
}

#[tauri::command]
pub async fn import_list(
    link: State<'_, KeeperLink>,
    entitlement: State<'_, Entitlement>,
) -> Result<Value, String> {
    let entitled = entitlement.require().await?;
    import_list_inner(link.inner(), &entitled).await
}
