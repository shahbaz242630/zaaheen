//! Frontend↔backend contract guards for the desktop UI.
//!
//! The UI in `dist/` has no automated behaviour coverage — it is vanilla JS
//! with no toolchain (deliberate: no node build, CSP `default-src 'self'`).
//! These tests close the two gaps that actually bit us, using nothing but
//! string analysis of the checked-in sources, so they need no JS runtime, no
//! DOM, and no new dependencies.
//!
//! ## Why these specific guards (UI slice 2, 2026-07-20)
//!
//! **1. The dialog trap.** `forget` (permanent delete) and `revoke` gated
//! themselves on `window.confirm`, which this webview renders as an OK-only
//! message box: the user cannot decline, so the destructive action ran
//! whatever they clicked. Found by hand during founder live-verification —
//! and note that a DOM-simulation test would NOT have caught it, because a
//! simulated browser implements `confirm` correctly. A source-level ban is
//! the honest guard for this class of bug.
//!
//! **2. Command wiring.** Registering a Tauri command touches FOUR files, and
//! getting any one wrong fails late and cryptically. Both build failures in
//! this session were exactly this:
//!   - `permissions/default.toml` missing an `allow-*` definition →
//!     *"Permission allow-X not found, expected one of …"* from the build
//!     script, nowhere near the code at fault.
//!   - `generate_handler!` referencing a re-exported path instead of the
//!     defining module → 20 macro-resolution errors, including for commands
//!     that previously worked.
//!
//! These tests fail fast, in the crate under test, naming the exact command
//! and the exact file that needs the entry.

/// The frontend script that calls into the backend.
const APP_JS: &str = include_str!("../dist/app.js");

/// Command modules, in `generate_handler!` registration order.
const COMMAND_SOURCES: &[(&str, &str)] = &[
    ("memory.rs", include_str!("../src/commands/memory.rs")),
    (
        "recently_deleted.rs",
        include_str!("../src/commands/recently_deleted.rs"),
    ),
    ("boundary.rs", include_str!("../src/commands/boundary.rs")),
    ("agent.rs", include_str!("../src/commands/agent.rs")),
    ("settings.rs", include_str!("../src/commands/settings.rs")),
    ("engine.rs", include_str!("../src/commands/engine.rs")),
    (
        "maintenance.rs",
        include_str!("../src/commands/maintenance.rs"),
    ),
    ("erasure.rs", include_str!("../src/commands/erasure.rs")),
    ("logs.rs", include_str!("../src/commands/logs.rs")),
    ("account.rs", include_str!("../src/commands/account.rs")),
    ("export.rs", include_str!("../src/commands/export.rs")),
    ("location.rs", include_str!("../src/commands/location.rs")),
    ("connect.rs", include_str!("../src/commands/connect.rs")),
    ("startup.rs", include_str!("../src/commands/startup.rs")),
    ("keeper.rs", include_str!("../src/commands/keeper.rs")),
    ("documents.rs", include_str!("../src/commands/documents.rs")),
    ("import.rs", include_str!("../src/commands/import.rs")),
    (
        "import_files.rs",
        include_str!("../src/commands/import_files.rs"),
    ),
    ("update.rs", include_str!("../src/commands/update.rs")),
    // No commands: the save-destination rule export.rs and logs.rs share.
    (
        "destination.rs",
        include_str!("../src/commands/destination.rs"),
    ),
];

/// The command modules' list, to hold [`COMMAND_SOURCES`] to it.
const COMMANDS_MOD_RS: &str = include_str!("../src/commands/mod.rs");

/// The markup, for guards that pin UI structure rather than wiring.
const INDEX_HTML: &str = include_str!("../dist/index.html");

/// The stylesheet, for guards on motion (the welcome's entrance).
const STYLES_CSS: &str = include_str!("../dist/styles.css");

const MAIN_RS: &str = include_str!("../src/main.rs");
const PERMISSIONS_TOML: &str = include_str!("../permissions/default.toml");
const CAPABILITIES_JSON: &str = include_str!("../capabilities/default.json");

// ---------------------------------------------------------------------------
// Tiny extraction helpers (plain `std` — no regex dependency).
// ---------------------------------------------------------------------------

/// Collect every substring that appears between `open` and the next `close`.
fn collect_between(haystack: &str, open: &str, close: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = haystack;
    while let Some(start) = rest.find(open) {
        let after = &rest[start + open.len()..];
        match after.find(close) {
            Some(end) => {
                out.push(after[..end].to_string());
                rest = &after[end..];
            }
            None => break,
        }
    }
    out
}

/// Command names the frontend invokes: `invoke("name"` / `invoke('name'`.
fn frontend_invoked_commands() -> Vec<String> {
    let mut names = collect_between(APP_JS, "invoke(\"", "\"");
    names.extend(collect_between(APP_JS, "invoke('", "'"));
    names.sort();
    names.dedup();
    names
}

/// Command names defined with `#[tauri::command]` across the command modules.
///
/// The attribute is always followed by the `pub async fn <name>(` wrapper, so
/// we take the first `fn ` after each attribute occurrence.
fn defined_commands() -> Vec<String> {
    let mut out = Vec::new();
    for (_file, src) in COMMAND_SOURCES {
        let mut rest = *src;
        while let Some(at) = rest.find("#[tauri::command]") {
            let after = &rest[at + "#[tauri::command]".len()..];
            if let Some(fn_at) = after.find("fn ") {
                let sig = &after[fn_at + 3..];
                let name: String = sig
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    out.push(name);
                }
            }
            rest = after;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Command names registered in `main.rs`'s `generate_handler!` block, taken
/// from the `commands::<module>::<name>,` lines.
fn registered_commands() -> Vec<String> {
    let block_start = MAIN_RS
        .find("generate_handler![")
        .expect("main.rs must contain a generate_handler! block");
    let block = &MAIN_RS[block_start..];
    let block_end = block
        .find("])")
        .expect("generate_handler! block must close");
    let block = &block[..block_end];

    let mut out = Vec::new();
    for line in block.lines() {
        let line = line.trim();
        if line.starts_with("//") || !line.contains("commands::") {
            continue;
        }
        // Take the final `::`-separated segment, minus the trailing comma.
        let name = line.trim_end_matches(',').rsplit("::").next().unwrap_or("");
        let name: String = name
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Command names granted by a `commands.allow = ["name"]` entry in
/// `permissions/default.toml`.
fn permitted_commands() -> Vec<String> {
    let mut out = Vec::new();
    for entry in collect_between(PERMISSIONS_TOML, "commands.allow = [", "]") {
        out.extend(collect_between(&entry, "\"", "\""));
    }
    out.sort();
    out.dedup();
    out
}

/// Convert a snake_case command name to its Tauri permission identifier.
fn permission_identifier(command: &str) -> String {
    format!("allow-{}", command.replace('_', "-"))
}

// ---------------------------------------------------------------------------
// Guard 1 — no native dialog may gate an action
// ---------------------------------------------------------------------------

#[test]
fn frontend_never_gates_an_action_on_a_native_dialog() {
    // `confirmAction(` is OUR promise-based in-app dialog and is the intended
    // replacement; strip it before looking for the native call so the check
    // is a plain substring search with no false positive on our own helper.
    let scrubbed = APP_JS.replace("confirmAction(", "");

    for banned in ["confirm(", "prompt("] {
        assert!(
            !scrubbed.contains(banned),
            "dist/app.js uses the native `{banned}` dialog.\n\
             This webview renders it as an OK-only message box: the user \
             CANNOT decline, so the guarded action runs no matter what they \
             click. This shipped in UI slice 1 on `forget` (PERMANENT delete) \
             and was only caught by hand.\n\
             Use `confirmAction({{ title, body, confirmLabel }})` instead — it \
             resolves true only on a real choice."
        );
    }
}

#[test]
fn frontend_confirm_helper_is_present_and_used_by_destructive_actions() {
    // The ban above is only meaningful while the replacement exists and the
    // two destructive surfaces actually route through it.
    assert!(
        APP_JS.contains("function confirmAction("),
        "dist/app.js must define confirmAction() — the native-dialog ban \
         assumes a working in-app replacement exists"
    );
    let uses = APP_JS.matches("await confirmAction(").count();
    assert!(
        uses >= 2,
        "expected both destructive actions (forget, revoke) to await \
         confirmAction(); found {uses} call site(s)"
    );
}

// ---------------------------------------------------------------------------
// Guard 1b — the irreversible action keeps its type-to-confirm gate
// (ADR-SEC-008)
// ---------------------------------------------------------------------------

/// `erase_everything` destroys the master key. It cannot be undone, and it
/// cannot be recovered from a copy of the data folder. A yes/no dialog is
/// too easy to click through for that, so the UI requires the user to type
/// a phrase.
///
/// This guard exists because the gate is pure convention: nothing in the
/// Rust command enforces it, so a UI refactor could quietly reduce the most
/// destructive action in the product to a single click and every other test
/// would still pass.
#[test]
fn erase_everything_is_gated_behind_a_typed_confirmation() {
    assert!(
        APP_JS.contains("ERASE_PHRASE"),
        "ADR-SEC-008: the typed-confirmation constant is gone from dist/app.js. \
         erase_everything permanently destroys the vault key and MUST NOT be \
         reachable from a single click."
    );
    assert!(
        INDEX_HTML.contains("id=\"erase-phrase\""),
        "ADR-SEC-008: the type-to-confirm input is missing from index.html"
    );

    // The invoke must be downstream of the phrase check, not merely present
    // somewhere in the file.
    let guard = APP_JS
        .find("if ($(\"erase-phrase\").value !== ERASE_PHRASE) return;")
        .expect(
            "ADR-SEC-008: eraseEverything() no longer early-returns on a phrase \
             mismatch, so the typed confirmation is decorative",
        );
    let call = APP_JS
        .find("invoke(\"erase_everything\")")
        .expect("dist/app.js must invoke erase_everything");
    assert!(
        guard < call,
        "ADR-SEC-008: the phrase check must run BEFORE invoke(\"erase_everything\"); \
         found the guard at {guard} and the call at {call}"
    );
}

/// The user must be told that uninstalling leaves their memories on disk.
/// Silence here is the actual product problem ADR-SEC-008 set out to fix —
/// a user who uninstalls a privacy product reasonably assumes it took its
/// data with it.
#[test]
fn settings_discloses_that_uninstalling_keeps_memories() {
    let html = INDEX_HTML.to_lowercase();
    assert!(
        html.contains("uninstall"),
        "ADR-SEC-008: the Settings tab no longer tells the user what happens to \
         their memories when they uninstall. Keeping data on uninstall is the \
         right default; keeping it SILENTLY is not."
    );
    assert!(
        INDEX_HTML.contains("id=\"data-location\""),
        "ADR-SEC-008: the vault location is no longer shown, so the disclosure \
         is not checkable by the user"
    );
}

#[test]
fn settings_offers_a_way_to_send_us_the_activity_record() {
    // ADR-SEC-017. Without a visible affordance the log exists but sits in a
    // hidden system folder, and "it broke" from a beta tester yields nothing —
    // which is the state ADR-SEC-014 was written to end.
    assert!(
        INDEX_HTML.contains("id=\"export-logs\""),
        "ADR-SEC-017: the Settings tab no longer offers a log export. The log \
         then only exists somewhere a non-technical tester cannot reach."
    );
    assert!(
        APP_JS.contains("invoke(\"export_logs\""),
        "the export button must actually call the command"
    );
}

#[test]
fn the_export_copy_promises_that_memories_are_not_included() {
    // The user is about to email this file to strangers. If the UI does not
    // say plainly that their memories are not in it, the honest answer for a
    // cautious person is "don't send it" -- and we lose the diagnostic.
    let html = INDEX_HTML.to_lowercase();
    let claim = html
        .find("none of your memories")
        .expect("ADR-SEC-017: the export section must state that memories are not included");
    let button = html
        .find("id=\"export-logs\"")
        .expect("export button must exist");
    assert!(
        claim < button,
        "the promise must be made BEFORE the button, not after it"
    );
}

#[test]
fn the_export_never_names_the_stack() {
    // ADR-086 white-label: user-visible copy describes capability and trust,
    // never the implementation.
    let html = INDEX_HTML.to_lowercase();
    // Deliberately NOT "rust": the white-label guidance asks for trust
    // language, and "trust" contains it. A guard that fires on the wording we
    // want people to use gets deleted rather than obeyed.
    for banned in ["tracing", "log file", "stdout", "subscriber", "tauri"] {
        assert!(
            !html.contains(banned),
            "the Settings copy names an implementation detail: {banned:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Guard 2 — the four-file command wiring must agree
// ---------------------------------------------------------------------------

#[test]
fn every_frontend_invoked_command_is_defined_in_rust() {
    let defined = defined_commands();
    for cmd in frontend_invoked_commands() {
        assert!(
            defined.contains(&cmd),
            "dist/app.js calls invoke(\"{cmd}\") but no `#[tauri::command] \
             fn {cmd}` exists in src/commands/.\nDefined commands: {defined:?}"
        );
    }
}

#[test]
fn every_frontend_invoked_command_is_registered_in_generate_handler() {
    let registered = registered_commands();
    for cmd in frontend_invoked_commands() {
        assert!(
            registered.contains(&cmd),
            "dist/app.js calls invoke(\"{cmd}\") but it is not registered in \
             main.rs's generate_handler!.\nAn unregistered command fails at \
             RUNTIME with a confusing error, not at build time.\nRegistered: \
             {registered:?}"
        );
    }
}

#[test]
fn every_registered_command_has_a_permission_definition() {
    // The failure this prevents: session 21's first build failure, where the
    // capability referenced `allow-list-recent-memories` but no such
    // permission was DEFINED. The build script's error names the permission,
    // not the file that should have declared it.
    let permitted = permitted_commands();
    for cmd in registered_commands() {
        assert!(
            permitted.contains(&cmd),
            "command `{cmd}` is registered in generate_handler! but has no \
             `commands.allow = [\"{cmd}\"]` entry in \
             permissions/default.toml.\nAdding a command is a TWO-file \
             permission change: permissions/default.toml DEFINES the \
             allow-* permission, capabilities/default.json only REFERENCES \
             it.\nPermitted: {permitted:?}"
        );
    }
}

#[test]
fn every_registered_command_is_referenced_by_the_default_capability() {
    // A permission that exists but is not granted to the window means the
    // command is silently unreachable from the UI at runtime.
    for cmd in registered_commands() {
        let identifier = permission_identifier(&cmd);
        assert!(
            CAPABILITIES_JSON.contains(&identifier),
            "command `{cmd}` has no `\"{identifier}\"` entry in \
             capabilities/default.json, so the webview cannot invoke it at \
             runtime even though it compiles."
        );
    }
}

#[test]
fn every_defined_command_is_registered() {
    // A defined-but-unregistered command is dead code that still carries a
    // permission surface. If one is ever intentionally withheld, this test is
    // the right place to record why.
    let registered = registered_commands();
    for cmd in defined_commands() {
        assert!(
            registered.contains(&cmd),
            "`#[tauri::command] fn {cmd}` is defined but never registered in \
             generate_handler! — either register it or delete it"
        );
    }
}

// ---------------------------------------------------------------------------
// Meta — the extractors themselves must not silently return nothing
// ---------------------------------------------------------------------------

#[test]
fn extractors_find_the_expected_command_surface() {
    // Without this, a parsing regression would turn every guard above into a
    // vacuous pass over an empty set — the classic "green because it tested
    // nothing" failure.
    let invoked = frontend_invoked_commands();
    let defined = defined_commands();
    let registered = registered_commands();
    let permitted = permitted_commands();

    assert!(
        invoked.len() >= 6,
        "expected the UI to invoke at least the 6 slice-1/2 commands, \
         found {invoked:?}"
    );
    assert!(
        defined.len() >= 10,
        "expected at least 10 defined commands after slice 2, found {defined:?}"
    );
    assert_eq!(
        defined, registered,
        "defined and registered command sets must match exactly"
    );
    assert_eq!(
        registered, permitted,
        "registered and permitted command sets must match exactly"
    );
}

/// Every command module is read by the guards above. Session 55 added
/// `connect.rs` and `startup.rs` without listing them, so their three
/// commands were invisible to every wiring check here (found by session 56's
/// first build).
#[test]
fn every_command_module_is_read_by_the_guards() {
    let listed: Vec<&str> = COMMAND_SOURCES.iter().map(|(file, _)| *file).collect();
    let modules: Vec<String> = COMMANDS_MOD_RS
        .lines()
        .filter_map(|line| line.trim().strip_prefix("pub mod "))
        .filter_map(|rest| rest.strip_suffix(';'))
        .map(|name| format!("{name}.rs"))
        .collect();
    assert!(modules.len() >= 13, "found {modules:?}");
    for module in &modules {
        assert!(
            listed.contains(&module.as_str()),
            "src/commands/{module} is not in COMMAND_SOURCES, so no guard here reads its commands"
        );
    }
}

// ---------------------------------------------------------------------------
// Guard 3 — the progress event name must agree across the language boundary
// ---------------------------------------------------------------------------

/// The event channel is a bare string declared independently in Rust
/// (`engine.rs::PROGRESS_EVENT`) and in JS (`app.js`'s listener). Nothing at
/// compile time connects them: rename one and the download still runs, the
/// UI still loads, and the progress bar simply never moves — a silent
/// failure of exactly the kind the command-wiring guard exists to prevent.
#[test]
fn progress_event_name_matches_between_rust_and_the_frontend() {
    const ENGINE_RS: &str = include_str!("../src/commands/engine.rs");

    let declared = collect_between(ENGINE_RS, "pub const PROGRESS_EVENT: &str = \"", "\"")
        .into_iter()
        .next()
        .expect("engine.rs must declare PROGRESS_EVENT as a string literal");

    assert!(
        APP_JS.contains(&format!("listenEvent(\"{declared}\"")),
        "dist/app.js must listen on the event name Rust emits.\n\
         Rust declares PROGRESS_EVENT = \"{declared}\", but app.js does not \
         listen for it. First-run progress would silently never appear."
    );
}

/// ADR-086 white-label: the event name crosses into frontend source, so it is
/// one rename away from putting a model name in the UI layer.
#[test]
fn progress_event_name_does_not_leak_the_stack() {
    const ENGINE_RS: &str = include_str!("../src/commands/engine.rs");
    let declared = collect_between(ENGINE_RS, "pub const PROGRESS_EVENT: &str = \"", "\"")
        .into_iter()
        .next()
        .expect("engine.rs must declare PROGRESS_EVENT");
    let lowered = declared.to_lowercase();

    for banned in ["qwen", "onnx", "bge", "phi", "gguf", "llama", "rerank"] {
        assert!(
            !lowered.contains(banned),
            "ADR-086: the progress event name must not name the stack \
             ('{banned}'); got \"{declared}\""
        );
    }
}

/// The maintenance-engine (Phi-4) download progress event carries the same
/// silent-failure and white-label risks as the recall one: rename it in Rust
/// and the Maintenance tab's progress line quietly stops moving; name the stack
/// in it and a model name leaks into the UI. Guard both (ADR-092/086).
#[test]
fn maintenance_progress_event_matches_frontend_and_does_not_leak() {
    const MAINTENANCE_RS: &str = include_str!("../src/commands/maintenance.rs");
    let declared = collect_between(
        MAINTENANCE_RS,
        "pub const MAINTENANCE_PROGRESS_EVENT: &str = \"",
        "\"",
    )
    .into_iter()
    .next()
    .expect("maintenance.rs must declare MAINTENANCE_PROGRESS_EVENT as a string literal");

    assert!(
        APP_JS.contains(&format!("listenEvent(\"{declared}\"")),
        "dist/app.js must listen on the maintenance event name Rust emits.\n\
         Rust declares MAINTENANCE_PROGRESS_EVENT = \"{declared}\", but app.js \
         does not listen for it — the tab's progress would silently never move."
    );

    let lowered = declared.to_lowercase();
    for banned in ["qwen", "onnx", "bge", "phi", "gguf", "llama", "rerank"] {
        assert!(
            !lowered.contains(banned),
            "ADR-086: the maintenance event name must not name the stack \
             ('{banned}'); got \"{declared}\""
        );
    }
}

#[test]
fn permission_identifier_maps_snake_case_to_kebab_case() {
    assert_eq!(
        permission_identifier("list_recent_memories"),
        "allow-list-recent-memories"
    );
    assert_eq!(permission_identifier("add_memory"), "allow-add-memory");
}

// ---------------------------------------------------------------------------
// Guard 4 — the engine-readiness states must agree across the language
// boundary (ADR-090)
// ---------------------------------------------------------------------------

/// `RerankerState::as_wire_str` in `vault-app` and the string the frontend
/// compares against in `app.js` are connected by nothing at compile time.
///
/// The failure this prevents is specifically nasty: rename the Rust side and
/// the engine still loads, search still works, and the "getting your recall
/// engine ready" line simply **never clears** — the app sits there claiming a
/// wait that finished minutes ago. That is worse than the bug ADR-090 set out
/// to fix, because it is a permanent lie rather than a temporary silence.
#[test]
fn engine_ready_state_matches_between_rust_and_the_frontend() {
    const APPLICATION_RS: &str = include_str!("../../vault-app/src/application.rs");
    const APP_JS: &str = include_str!("../dist/app.js");

    // The one state the UI branches on. If Rust stops emitting it, the note
    // can never be shown; if the frontend stops checking it, it can never be
    // hidden.
    assert!(
        APPLICATION_RS.contains(r#"Self::Preparing => "preparing""#),
        "vault-app must map RerankerState::Preparing to the wire string \
         \"preparing\" — the frontend branches on exactly that value"
    );
    assert!(
        APP_JS.contains(r#"engineReady.state === "preparing""#),
        "app.js must branch on the \"preparing\" wire string; without it the \
         readiness note can never be shown or cleared"
    );

    // The two terminal states must NOT be treated as a wait. A spinner shown
    // for these would never resolve — the dishonesty ADR-090 exists to remove.
    for terminal in ["not_configured", "unavailable"] {
        assert!(
            APPLICATION_RS.contains(&format!(r#"=> "{terminal}""#)),
            "vault-app must declare the \"{terminal}\" wire string"
        );
    }
}

/// The readiness states cross into user-visible logic, so they fall under the
/// same white-label rule as every other string the UI can branch on.
#[test]
fn engine_ready_states_do_not_leak_the_stack() {
    const APPLICATION_RS: &str = include_str!("../../vault-app/src/application.rs");

    for state in ["not_configured", "unavailable", "preparing", "ready"] {
        assert!(
            APPLICATION_RS.contains(&format!(r#"=> "{state}""#)),
            "expected wire string \"{state}\" to be declared"
        );
        for banned in ["qwen", "onnx", "bge", "phi", "gguf", "llama", "rerank"] {
            assert!(
                !state.contains(banned),
                "ADR-086: readiness state must not name the stack ('{banned}'); \
                 got \"{state}\""
            );
        }
    }
}

/// The user-facing readiness copy must not name the stack either (ADR-086),
/// and must not promise that recall is unavailable — it is not. Search works
/// throughout, on the retriever's own order (ADR-089).
#[test]
fn engine_ready_note_is_white_label_and_does_not_claim_search_is_broken() {
    const APP_JS: &str = include_str!("../dist/app.js");

    let note = APP_JS
        .split("Getting your recall engine ready")
        .nth(1)
        .expect("app.js must contain the readiness note copy");
    let sentence = note.split('"').next().unwrap_or("").to_lowercase();

    for banned in [
        "qwen", "onnx", "bge", "phi", "gguf", "llama", "rerank", "model",
    ] {
        assert!(
            !sentence.contains(banned),
            "ADR-086: readiness copy must not name the stack ('{banned}')"
        );
    }
    assert!(
        sentence.contains("you can search now"),
        "the readiness note must tell the user search still works — ADR-089 \
         degrades rather than failing, and the copy must not imply otherwise"
    );
}

// ---------------------------------------------------------------------------
// Guard 5 — the lock screen and the account (S3 step 4d-2,
// SIGNIN-DESIGN.md §8.38 and §8.39)
//
// The same honesty as every guard above: these read the shipped source, so
// they pin structure and wording, not behaviour in a running webview. That
// is weaker than a behaviour test and is said here rather than implied. Each
// was run failing first, and the key ones were planted (§8.39's evidence).
// ---------------------------------------------------------------------------

/// `app.js` as code: line endings normalised (this checkout is CRLF, CI's is
/// LF — §8.38's lesson) and comments removed, whole-line and trailing, so a
/// guard never fires on a sentence *describing* the rule it checks (§8.37: a
/// source test reads prose as code otherwise).
fn js_code() -> String {
    APP_JS
        .replace("\r\n", "\n")
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .map(strip_trailing_comment)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Drop a trailing `// …` comment, but only where the `//` is outside a
/// string: an even number of `"` and backticks before it. No string in
/// `app.js` contains `//`; `extractors_for_the_lock_guards_find_real_code`
/// would notice a cut that ate code.
fn strip_trailing_comment(line: &str) -> &str {
    let mut search = 0;
    while let Some(found) = line[search..].find("//") {
        let at = search + found;
        let before = &line[..at];
        if (before.matches('"').count() + before.matches('`').count()) % 2 == 0 {
            return line[..at].trim_end();
        }
        search = at + 2;
    }
    line
}

/// The markup, line endings normalised.
fn html() -> String {
    INDEX_HTML.replace("\r\n", "\n")
}

/// One top-level function of `app.js`. By the file's own style it opens at
/// column 0 (`function name(` or `async function name(`) and closes at the
/// next line that is exactly `}`, or on its own line for a one-liner. The
/// split is exact for that style and panics, rather than guessing, if the
/// style changes.
struct JsFunction {
    name: String,
    body: String,
    start: usize,
    end: usize,
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn top_level_functions(code: &str) -> Vec<JsFunction> {
    let mut out = Vec::new();
    let mut open: Option<(String, usize)> = None;
    let mut offset = 0;
    for line in code.split_inclusive('\n') {
        let text = line.trim_end_matches('\n');
        let declared = text
            .strip_prefix("async function ")
            .or_else(|| text.strip_prefix("function "))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| is_ident_char(*c))
                    .collect::<String>()
            });
        if let Some(name) = declared {
            assert!(
                open.is_none(),
                "app.js: `{name}` opens before `{}` has closed. The column-0 style these \
                 guards read has changed; fix the file or the reader, never both at once.",
                open.as_ref().map_or("", |(n, _)| n.as_str())
            );
            let one_liner = text.trim_end().ends_with('}')
                && text.matches('{').count() == text.matches('}').count();
            if one_liner {
                out.push(JsFunction {
                    name,
                    body: text.to_string(),
                    start: offset,
                    end: offset + line.len(),
                });
            } else {
                open = Some((name, offset));
            }
        } else if text == "}" {
            if let Some((name, start)) = open.take() {
                let end = offset + line.len();
                out.push(JsFunction {
                    name,
                    body: code[start..end].to_string(),
                    start,
                    end,
                });
            }
        }
        offset += line.len();
    }
    assert!(open.is_none(), "app.js: a top-level function never closes");
    out
}

fn js_function<'a>(functions: &'a [JsFunction], name: &str) -> &'a JsFunction {
    functions
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("app.js defines no top-level function `{name}`"))
}

/// Does `text` call `name(` itself — not `x.name(`, not `somename(`?
fn calls(text: &str, name: &str) -> bool {
    let needle = format!("{name}(");
    text.match_indices(&needle).any(|(at, _)| {
        !matches!(text[..at].chars().next_back(), Some(c) if is_ident_char(c) || c == '.')
    })
}

/// Does `text` mention `name` as a whole word?
fn mentions(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = !matches!(text[..at].chars().next_back(), Some(c) if is_ident_char(c));
        let after = !matches!(text[at + name.len()..].chars().next(), Some(c) if is_ident_char(c));
        before && after
    })
}

/// The argument text of every `setTimeout(` / `setInterval(` /
/// `requestAnimationFrame(` call, up to its matching `)`.
fn timer_arguments(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for timer in ["setTimeout(", "setInterval(", "requestAnimationFrame("] {
        for (at, _) in code.match_indices(timer) {
            if code[..at].chars().next_back().is_some_and(is_ident_char) {
                continue;
            }
            let args = &code[at + timer.len()..];
            let mut depth = 1usize;
            let mut end = args.len();
            for (i, c) in args.char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end = i;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            out.push(args[..end].to_string());
        }
    }
    out
}

/// The commands one piece of code invokes.
fn invoked_in(text: &str) -> Vec<String> {
    let mut names = collect_between(text, "invoke(\"", "\"");
    names.sort();
    names.dedup();
    names
}

#[test]
fn extractors_for_the_lock_guards_find_real_code() {
    // Without this, a reader that silently found nothing would turn every
    // guard below into a vacuous pass.
    let code = js_code();
    let functions = top_level_functions(&code);
    assert!(
        functions.len() >= 60,
        "found only {} top-level functions in app.js",
        functions.len()
    );
    for name in ["invoke", "esc", "$", "init", "askAccess", "renderLock"] {
        js_function(&functions, name);
    }
    for f in &functions {
        assert!(
            !f.body.contains("\nfunction ") && !f.body.contains("\nasync function "),
            "`{}` swallowed the function after it",
            f.name
        );
    }
    assert!(
        code.contains("document.addEventListener(\"DOMContentLoaded\""),
        "stripping comments ate code"
    );

    assert!(calls("a(); x.b(1);", "a"));
    assert!(!calls("x.a(1);", "a"));
    assert!(!calls("ba(1);", "a"));
    assert!(mentions("f(onPaid, 3)", "onPaid"));
    assert!(!mentions("onPaidLater()", "onPaid"));
    assert_eq!(
        timer_arguments("setTimeout(() => go(1), 5); clearTimeout(t);"),
        vec!["() => go(1), 5".to_string()]
    );
    assert_eq!(strip_trailing_comment("x = 1; // note"), "x = 1;");
    assert_eq!(strip_trailing_comment("s = \"a//b\";"), "s = \"a//b\";");
}

/// The functions allowed to ask `account_access`, each with its §8.38
/// reason: *"It is asked when the app opens and after an account action,
/// never on a timer."* A new asker is a decision, made here where a reviewer
/// sees it.
const ACCESS_ASKED_FROM: &[(&str, &str)] = &[
    ("enterApp", "the app opens"),
    (
        "beginAccount",
        "the person signed in or created an account (both buttons, §8.41)",
    ),
    ("onSignOut", "the person signed out"),
    ("onPaid", "the person pressed \"I've paid\""),
    ("onRetry", "the person pressed \"Try again\""),
    (
        "afterCheckout",
        "a checkout's wait ended: once, after the wait, never inside it",
    ),
];

/// What nothing that reaches `account_access` may contain: anything that
/// repeats on its own.
const REPEATS: &[&str] = &[
    "setTimeout(",
    "setInterval(",
    "requestAnimationFrame(",
    "while (",
    "while(",
    "for (",
    "for(",
    "sleep(",
];

/// **§8.38's obligation on this step: `account_access` is never asked on a
/// timer.** A served ask records a use (§4), so a window that polled it
/// would keep `last_active_anchor` current for as long as it stayed open,
/// and the 30-days-unused sign-out would never fire. Nothing in 4d-1
/// enforced it. This does, in four parts:
///
/// 1. exactly one `invoke("account_access")`, inside `askAccess`;
/// 2. `askAccess` is called only by [`ACCESS_ASKED_FROM`];
/// 3. neither it nor anything that reaches it — directly or through other
///    functions — contains a timer or a loop;
/// 4. no timer is handed any of those functions;
/// 5. anywhere one of them is handed over as a callback rather than called,
///    it is to a button's `click`, and nothing that reaches the lock
///    registers a listener for anything else. (The independent review found
///    parts 1–4 blind to `window.addEventListener("focus", askAccess)`,
///    which would ask the lock on every focus; §8.39.)
///
/// Part 3 is why the checkout wait (`waitForPayment`) only refreshes and
/// returns, and `afterCheckout` asks once, after it.
#[test]
fn account_access_is_never_asked_on_a_timer() {
    let code = js_code();
    let functions = top_level_functions(&code);

    // 1
    let asks: Vec<usize> = code
        .match_indices("invoke(\"account_access\"")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(
        asks.len(),
        1,
        "account_access must be asked in exactly one place, askAccess; found {}",
        asks.len()
    );
    let ask = js_function(&functions, "askAccess");
    assert!(
        ask.start <= asks[0] && asks[0] < ask.end,
        "the one invoke(\"account_access\") must be inside askAccess"
    );
    for (at, _) in code.match_indices("askAccess(") {
        assert!(
            functions.iter().any(|f| f.start <= at && at < f.end),
            "askAccess is called outside a named top-level function (byte {at}), \
             where this guard cannot see what repeats it"
        );
    }

    // 2
    let mut direct: Vec<&str> = functions
        .iter()
        .filter(|f| f.name != "askAccess" && calls(&f.body, "askAccess"))
        .map(|f| f.name.as_str())
        .collect();
    direct.sort_unstable();
    let mut allowed: Vec<&str> = ACCESS_ASKED_FROM.iter().map(|(n, _)| *n).collect();
    allowed.sort_unstable();
    assert_eq!(
        direct, allowed,
        "the functions that ask account_access changed. Each asker is a decision \
         (§8.38: at open and after an account action, never on a timer): add it to \
         ACCESS_ASKED_FROM with its reason, or don't ask there."
    );

    // 3
    let mut reaching: Vec<String> = vec!["askAccess".to_string()];
    loop {
        let before = reaching.len();
        for f in &functions {
            if !reaching.contains(&f.name) && reaching.iter().any(|r| calls(&f.body, r)) {
                reaching.push(f.name.clone());
            }
        }
        if reaching.len() == before {
            break;
        }
    }
    for name in &reaching {
        let f = js_function(&functions, name);
        for repeat in REPEATS {
            assert!(
                !f.body.contains(repeat),
                "`{name}` reaches account_access and contains `{repeat}`: it could ask \
                 the lock again and again while the window stays open (§8.38)"
            );
        }
    }

    // 4
    let timers = timer_arguments(&code);
    assert!(
        timers.len() >= 5,
        "found only {} timer calls in app.js, so this part checks nothing",
        timers.len()
    );
    for args in &timers {
        for name in &reaching {
            assert!(
                !mentions(args, name),
                "a timer is handed `{name}`, which reaches account_access: `{args}`"
            );
        }
    }

    // 5
    let mut handed_to_a_click = 0;
    for name in &reaching {
        for (at, _) in code.match_indices(name.as_str()) {
            let before = code[..at].chars().next_back();
            let after = code[at + name.len()..].chars().next();
            let whole_word = !matches!(before, Some(c) if is_ident_char(c))
                && !matches!(after, Some(c) if is_ident_char(c));
            if !whole_word || after == Some('(') {
                continue; // a call, or a longer name: parts 2 and 3 see those
            }
            let line_start = code[..at].rfind('\n').map_or(0, |n| n + 1);
            assert!(
                code[line_start..at].ends_with("addEventListener(\"click\", "),
                "`{name}` reaches account_access and is handed over as a callback \
                 other than a button's click: `{}`. Only a person's click may lead to \
                 the lock being asked (§8.38).",
                code[line_start..].lines().next().unwrap_or("").trim()
            );
            handed_to_a_click += 1;
        }
    }
    assert!(
        handed_to_a_click >= 5,
        "found only {handed_to_a_click} buttons wired to functions that ask the lock, \
         so part 5 checks nothing"
    );
    for name in &reaching {
        let f = js_function(&functions, name);
        for (at, _) in f.body.match_indices("addEventListener(") {
            assert!(
                f.body[at..].starts_with("addEventListener(\"click\""),
                "`{name}` reaches account_access and registers a listener for something \
                 other than a click"
            );
        }
        assert!(
            !f.body.contains("listenEvent("),
            "`{name}` reaches account_access and listens for backend events, which \
             arrive on their own"
        );
    }
}

/// §8.26 §4, amended in §8.49 (founder s85): after a checkout, every 10 s
/// for 5 min, then every 30 s, for up to 30 min, plus "I've paid" and "Not
/// now". The wait refreshes and does nothing else (it never asks the lock;
/// `afterCheckout` does that once, after it) and it ends.
#[test]
fn the_checkout_wait_refreshes_for_thirty_minutes_and_ends() {
    let code = js_code();
    for constant in [
        "const CHECKOUT_POLL_MS = 10 * 1000;",
        "const CHECKOUT_POLL_SLOW_MS = 30 * 1000;",
        "const CHECKOUT_POLL_FAST_FOR_MS = 5 * 60 * 1000;",
        "const CHECKOUT_POLL_FOR_MS = 30 * 60 * 1000;",
    ] {
        assert!(code.contains(constant), "{constant}");
    }
    let functions = top_level_functions(&code);
    let wait = js_function(&functions, "waitForPayment");
    for needle in [
        "const until = started + CHECKOUT_POLL_FOR_MS;",
        "while (Date.now() < until && account.checkout === wait)",
        "await napUnlessBack(wait, fast ? CHECKOUT_POLL_MS : CHECKOUT_POLL_SLOW_MS);",
    ] {
        assert!(
            wait.body.contains(needle),
            "waitForPayment no longer contains `{needle}`: the wait must slow              down after 5 min and end after 30"
        );
    }
    assert_eq!(
        invoked_in(&wait.body),
        vec!["account_refresh_now".to_string()],
        "the checkout wait may only refresh"
    );
}

/// §8.49 (founder s85): closing Paddle's checkout without paying left the
/// app on "Waiting for your payment" for minutes. Coming back to the window
/// checks at once and, with no payment, says so; "Not now" ends the wait.
/// The focus listener only wakes the wait: it never asks the lock (§8.39),
/// and it invokes nothing itself.
#[test]
fn coming_back_checks_at_once_and_not_now_ends_the_wait() {
    let html = html();
    for el in [
        "<p id=\"account-paying-back\" class=\"set-desc\" aria-live=\"polite\"></p>",
        "<button id=\"account-notnow\" class=\"btn-quiet\">Not now</button>",
        "<p id=\"lock-paying-back\" class=\"lock-note\" aria-live=\"polite\"></p>",
        "<button id=\"lock-notnow\" class=\"btn-quiet\">Not now</button>",
    ] {
        assert!(html.contains(el), "{el}");
    }
    let code = js_code();
    assert!(code.contains(
        "const NO_PAYMENT_YET = \"No payment yet. If you closed the checkout without paying, choose Not now.\";"
    ));
    let functions = top_level_functions(&code);
    let focus = js_function(&functions, "onWindowFocus");
    assert!(
        invoked_in(&focus.body).is_empty(),
        "focus invokes nothing itself"
    );
    assert!(!focus.body.contains("askAccess"));
    assert!(focus.body.contains("wait.back = true;"));
    assert!(focus.body.contains("wait.wake();"));
    assert!(focus.body.contains("syncAccount();"));
    let not_now = js_function(&functions, "onNotNow");
    assert!(
        invoked_in(&not_now.body).is_empty(),
        "Not now invokes nothing"
    );
    assert!(not_now.body.contains("account.checkout = null;"));
    let wait = js_function(&functions, "waitForPayment");
    assert!(wait.body.contains("if (cameBack && !wait.noPaymentYet) {"));
    let init = js_function(&functions, "init");
    for wire in [
        "window.addEventListener(\"focus\", onWindowFocus);",
        "$(\"account-notnow\").addEventListener(\"click\", onNotNow);",
        "$(\"lock-notnow\").addEventListener(\"click\", onNotNow);",
    ] {
        assert!(init.body.contains(wire), "{wire}");
    }
}

/// Every code a gated command can be refused with has a screen, and every
/// screen has words. A code with no screen would leave somebody looking at
/// a lock with no way out.
#[test]
fn every_lock_code_opens_its_own_lock_screen() {
    use vault_tauri::guard::{
        ERR_LOCKED_CANNOT_CONFIRM, ERR_LOCKED_SIGNED_OUT, ERR_LOCKED_SUBSCRIPTION_ENDED,
        ERR_LOCKED_TRIAL_ENDED, ERR_LOCKED_UNLOCKING,
    };

    let code = js_code();
    let map = collect_between(&code, "const LOCK_VARIANT = {", "};")
        .into_iter()
        .next()
        .expect("app.js maps each lock code to its screen in LOCK_VARIANT");
    let copy = collect_between(&code, "const LOCK_COPY = {", "\n};")
        .into_iter()
        .next()
        .expect("app.js holds each lock screen's words in LOCK_COPY");

    for lock_code in [
        ERR_LOCKED_SIGNED_OUT,
        ERR_LOCKED_CANNOT_CONFIRM,
        ERR_LOCKED_TRIAL_ENDED,
        ERR_LOCKED_SUBSCRIPTION_ENDED,
        ERR_LOCKED_UNLOCKING,
    ] {
        let variant = collect_between(&map, &format!("{lock_code}: \""), "\"")
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("{lock_code} has no lock screen in LOCK_VARIANT"));
        assert!(
            copy.contains(&format!("{variant}: {{")),
            "LOCK_VARIANT sends {lock_code} to `{variant}`, which LOCK_COPY has no words for"
        );
    }

    // §8.38's "close and reopen" screen: told apart from "check your
    // connection" by the account view, never by guessing.
    assert!(copy.contains("reopen: {"), "LOCK_COPY has no reopen screen");
    let functions = top_level_functions(&code);
    let pick = js_function(&functions, "lockVariant");
    assert!(
        pick.body
            .contains("!view.signed_in && view.state === \"cannot_confirm\""),
        "the reopen screen is for an account this computer could not read at all"
    );
    assert!(
        pick.body.contains("|| \"cannot_confirm\""),
        "an unknown lock code must fall back to the try-again screen"
    );
}

/// BRD §1.6 amendment 1 and §8.26 §6: whatever the reason for the lock, the
/// person can always take their memories and can always reach us. So the
/// export and the address live in the lock screen's foot, outside every
/// reason's own buttons, and the code that picks a reason never touches them.
#[test]
fn the_lock_screen_always_offers_the_export_and_the_support_email() {
    let html = html();
    let lock = collect_between(&html, "id=\"screen-lock\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has a lock screen");
    let foot = lock
        .split_once("class=\"lock-foot\"")
        .expect("the lock screen has a foot, outside every reason's own buttons")
        .1;
    assert!(
        foot.contains("id=\"lock-export\""),
        "Download my memories is not in the lock screen's foot"
    );
    assert!(
        foot.contains("customerservice@zaaheen.com"),
        "the support address is not in the lock screen's foot"
    );

    let code = js_code();
    let functions = top_level_functions(&code);
    let render = js_function(&functions, "renderLock");
    for part in ["lock-export", "lock-foot", "lock-help"] {
        assert!(
            !render.body.contains(part),
            "renderLock touches `{part}`: the export and the address must stay \
             whatever the reason for the lock"
        );
    }
    assert!(
        code.contains("$(\"lock-export\").addEventListener(\"click\", onLockExport)"),
        "the lock screen's Download button is not wired"
    );
    assert!(calls(
        &js_function(&functions, "onLockExport").body,
        "exportMemories"
    ));
    assert!(js_function(&functions, "exportMemories")
        .body
        .contains("invoke(\"export_memories\""));
}

/// §8.42 (founder, session 55): the lock screen's download is offered
/// whenever this computer has memories, and hidden only where there is
/// nothing to take. The rule is the count, never the reason for the lock
/// (the test above still holds: `renderLock` does not touch it). Hidden only
/// on a count that reads exactly zero; a count that cannot be read shows it,
/// because hiding it from somebody with memories is the failure that
/// matters. It starts shown, so nothing has to go right for it to appear.
#[test]
fn the_lock_screen_offers_the_export_whenever_there_are_memories() {
    let html = html();
    let foot = html
        .split_once("class=\"lock-foot\"")
        .expect("the lock screen has a foot")
        .1;
    let box_at = foot
        .find("<div id=\"lock-export-box\">")
        .expect("the download sits in its own box in the foot, and starts shown");
    let button_at = foot
        .find("id=\"lock-export\"")
        .expect("the download button is in the foot");
    assert!(box_at < button_at, "the download button is outside its box");

    let code = js_code();
    let functions = top_level_functions(&code);
    let render = &js_function(&functions, "renderLockExport").body;
    assert!(
        render.contains("invoke(\"get_settings_info\")"),
        "the count comes from the command already on the locked allowlist"
    );
    assert!(
        render.contains(
            "none = info !== null && typeof info === \"object\" && info.memory_count === 0;"
        ),
        "hidden on exactly zero, nothing looser"
    );
    assert_eq!(
        render.matches("none =").count(),
        2,
        "`none` starts false and is set once, from the count"
    );
    let unsure = render
        .split_once("} catch {")
        .expect("a count that cannot be read is caught")
        .1
        .split_once('}')
        .expect("the catch closes")
        .0;
    assert!(
        render.contains("let none = false;") && !unsure.contains("none"),
        "a count that cannot be read must leave the download shown"
    );
    assert!(render.contains("$(\"lock-export-box\").classList.toggle(\"hidden\", none)"));
    assert!(
        js_function(&functions, "showScreen")
            .body
            .contains("if (name === \"lock\") renderLockExport();"),
        "asked each time the lock screen is entered"
    );
}

/// The lock screen's words, founder-approved 2026-09-21 (session 51: *"yes
/// partner go with that wording"*; `SIGNIN-DESIGN.md` §8.39), plus the
/// support address (founder, same day). Pinned so an edit is a decision, not
/// a drift.
const APPROVED_LOCK_WORDING: &[&str] = &[
    // every version
    "Download my memories",
    "Save everything you've kept as one file. It's yours, whether or not you subscribe.",
    "Need help?",
    "customerservice@zaaheen.com",
    // 1. not signed in
    "Sign in to open your memories.",
    // "on the next page" dropped with the Create an account button (founder,
    // session 54, SIGNIN-DESIGN.md §8.41: "wording is good").
    "Your memories are on this computer, encrypted, just as you left them. Sign in to your \
     Zaaheen account to open them. New to Zaaheen? Create an account, and your 30-day free \
     trial starts straight away. No card is needed.",
    "This opens your web browser. Signing in never shares your memories with us. They stay \
     locked on this computer.",
    "Finish signing in in your browser, then come back here.",
    // the setup's step and both buttons (§8.41)
    "Create your Zaaheen account, or sign in.",
    "Your 30-day free trial starts when you create your account, and no card is needed.",
    "Create an account",
    "Finish creating your account in your browser, then come back here.",
    // 2. trial ended
    "Your free trial has ended.",
    "Subscribe to keep using your memories. Nothing has been deleted. Everything you kept is \
     still here on this computer.",
    "$5 a month",
    "$48 a year (save $12)",
    "Payment opens in your browser. Tax is added at checkout where it applies. Cancel anytime.",
    "Finish paying in your browser. Zaaheen unlocks by itself as soon as your payment comes \
     through.",
    "I've paid",
    "We haven't seen your payment yet. It can take a minute, so try again shortly.",
    "Not you?",
    // 3. subscription ended
    "Your subscription has ended.",
    "Subscribe again to keep using your memories. Nothing has been deleted. Everything you \
     kept is still here on this computer.",
    // 4. could not check
    "We couldn't confirm your subscription.",
    "Zaaheen couldn't reach us to check your subscription. Check your internet connection, \
     then try again. Only your subscription is checked, never your memories.",
    "Try again",
    "Still couldn't connect. Check your internet connection and try again in a moment.",
    // 5. needs reopening
    "Zaaheen couldn't open your account on this computer.",
    "Closing Zaaheen and opening it again usually fixes this. If it keeps happening, email us \
     at the address below.",
    "Close Zaaheen",
];

#[test]
fn the_lock_screen_says_what_the_founder_approved() {
    let shipped = format!("{APP_JS}\n{INDEX_HTML}").replace("\r\n", "\n");
    for line in APPROVED_LOCK_WORDING {
        assert!(
            shipped.contains(line),
            "a founder-approved line is gone or has changed: {line:?}. Changing the \
             lock screen's words is the founder's decision (§8.39)."
        );
    }
}

/// §8.38: *"make the frontend treat any `locked_*` rejection from a gated
/// command as the same signal, so that a subscription that lapses while the
/// app is open reaches the lock screen on the next action."* One place, the
/// central `invoke` wrapper, rather than fifteen call sites.
#[test]
fn a_refused_command_takes_the_person_to_the_lock_screen() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let wrapper = js_function(&functions, "invoke");
    let check = wrapper
        .body
        .find("friendlyLockError(raw)")
        .expect("the invoke wrapper no longer recognises a lock rejection");
    let show = wrapper.body.find("showLock(raw)").expect(
        "the invoke wrapper no longer sends a lock rejection to the lock screen, so a \
         subscription that lapses while the app is open never reaches it",
    );
    assert!(
        check < show,
        "showLock must follow the lock-code check, or every error opens the lock screen"
    );
}

/// The handoff's finding: `ensure_recall_engine`, `recall_engine_state`,
/// `warm_recall_engine` and the maintenance calls are gated, so starting them
/// when the window opens gets a fresh install's first download refused before
/// anybody could sign in. They start only once the lock has said yes.
#[test]
fn nothing_gated_starts_before_the_lock_has_answered() {
    let code = js_code();
    let functions = top_level_functions(&code);

    let init = js_function(&functions, "init");
    for starter in [
        "startEngineFetch",
        "pollEngineReady",
        "warmEngine",
        "startMaintenanceFetch",
        "catchUpMaintenanceIfDue",
        // ADR-105 L-e: the location commands are gated too.
        "refreshLocation",
        "renderLocationStep",
        "refreshLocationNotice",
        "renderMoveSection",
    ] {
        assert!(
            !calls(&init.body, starter),
            "init() calls `{starter}`, a gated command, before the lock has answered"
        );
    }

    let work = js_function(&functions, "startEntitledWork");
    for starter in [
        "startEngineFetch",
        "pollEngineReady",
        "startMaintenanceFetch",
        "catchUpMaintenanceIfDue",
    ] {
        assert!(
            calls(&work.body, starter),
            "startEntitledWork no longer starts `{starter}`"
        );
    }

    let callers: Vec<&str> = functions
        .iter()
        .filter(|f| f.name != "startEntitledWork" && calls(&f.body, "startEntitledWork"))
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(
        callers,
        ["routeAfterAccess"],
        "the gated background work must start from one place, after the lock answers"
    );
    let route = js_function(&functions, "routeAfterAccess");
    let open_branch = route
        .body
        .split_once("if (locked === null) {")
        .expect("routeAfterAccess has an open branch")
        .1
        .split_once("return;")
        .expect("the open branch returns")
        .0;
    assert!(
        calls(open_branch, "startEntitledWork"),
        "startEntitledWork must run on the branch where the lock said yes"
    );
    // ... and only there: a second call on the locked branch would start
    // gated work that is refused, and show a locked person half an app.
    assert_eq!(
        route.body.matches("startEntitledWork(").count(),
        1,
        "routeAfterAccess must start the gated work once, on the open branch only"
    );
}

/// The handoff: the onboarding sign-in step is placed **before** the
/// recall-engine download and the first memory, because both are gated.
/// Since ADR-105 L-e the location step (gated too) comes next.
#[test]
fn a_new_install_signs_in_before_its_first_gated_step() {
    let code = js_code();
    assert!(
        code.contains(
            "const ONBOARDING_WITH_SIGN_IN = [\"welcome\", \"signin\", \"location\", \"connect\", \"memory\", \"maintenance\"];"
        ),
        "the sign-in step must come straight after the welcome, before anything gated"
    );
    assert!(
        code.contains(
            "const ONBOARDING = [\"welcome\", \"location\", \"connect\", \"memory\", \"maintenance\"];"
        ),
        "a build without sign-in starts at the location step"
    );
    assert!(
        html().contains("id=\"screen-signin\""),
        "index.html has no sign-in step"
    );

    let functions = top_level_functions(&code);
    let begin = js_function(&functions, "beginSetup");
    let signed_out = begin
        .body
        .find("locked_signed_out")
        .expect("beginSetup does not look for a signed-out computer");
    let to_signin = begin
        .body
        .find("showScreen(\"signin\")")
        .expect("beginSetup never goes to the sign-in step");
    assert!(signed_out < to_signin);
}

/// ADR-SEC-027's address came from the account service; it is shown as text
/// and never as markup (BRD §11.12's webview checklist).
#[test]
fn the_signed_in_address_is_only_ever_text() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let readers: Vec<&JsFunction> = functions
        .iter()
        .filter(|f| f.body.contains(".email"))
        .collect();
    assert!(
        !readers.is_empty(),
        "no function shows the signed-in address, so this checks nothing"
    );
    for f in readers {
        for markup in ["innerHTML", "outerHTML", "insertAdjacentHTML"] {
            assert!(
                !f.body.contains(markup),
                "`{}` reads the signed-in address and writes `{markup}`",
                f.name
            );
        }
        assert!(
            f.body.contains("textContent"),
            "`{}` reads the signed-in address but never shows it with textContent",
            f.name
        );
    }
}

/// §8.26 §6: *"Trial reminders: desktop banner from day 23"* — the last
/// seven days of thirty — plus the payment-failed banner and §4's clock
/// notice, in their locked words.
#[test]
fn the_banners_are_the_ones_the_design_asks_for() {
    let code = js_code();
    assert!(
        code.contains("const TRIAL_BANNER_DAYS = 7;"),
        "the trial banner starts on day 23 of 30"
    );
    let functions = top_level_functions(&code);
    let banners = js_function(&functions, "bannerLines");
    for needle in [
        "view.state === \"trial\" && view.days_left !== null",
        "lines.push(trialLine(view.days_left))",
        "view.state === \"payment_failed\"",
        "view.clock_wrong",
        // §8.26 §4, word for word.
        "Your computer's clock is wrong. Set it to update automatically.",
    ] {
        assert!(
            banners.body.contains(needle),
            "bannerLines no longer contains `{needle}`"
        );
    }
}

/// SIGNIN-DESIGN §8.46 (founder, s82): the trial shows on the home screen from
/// its first day, quietly; the Subscribe button only in its last seven days
/// (§8.26 §6's banner, unchanged). Payers see no trial line at all.
#[test]
fn the_trial_shows_from_its_first_day_and_asks_only_in_its_last_week() {
    let code = js_code();
    assert!(code.contains("const TRIAL_DAYS = 30;"));
    let functions = top_level_functions(&code);
    let line = js_function(&functions, "trialLine");
    for needle in [
        "if (days >= TRIAL_DAYS) return { text: `Your ${TRIAL_DAYS}-day free trial has started.` };",
        "if (days > TRIAL_BANNER_DAYS) return { text: `${days} days left in your free trial.` };",
        "return { text: trialEndsLine(days), action: \"subscribe\", label: \"Subscribe\" };",
    ] {
        assert!(line.body.contains(needle), "trialLine no longer contains `{needle}`");
    }
    // Only the last week's line carries a button.
    assert_eq!(line.body.matches("action:").count(), 1);
    // Only a trial gets a trial line.
    let banners = js_function(&functions, "bannerLines");
    assert_eq!(banners.body.matches("trialLine(").count(), 1);
}

/// §8.26 §7: *"dialog says the subscription continues until cancelled, with
/// the portal link"*. The link is a button: no URL crosses into the webview
/// (ADR-SEC-026).
#[test]
fn delete_everything_says_the_subscription_continues() {
    let html = html();
    let confirm = collect_between(&html, "id=\"erase-confirm\"", "id=\"erase-phrase\"")
        .into_iter()
        .next()
        .expect("index.html has the erase confirmation");
    assert!(
        confirm.contains("does not cancel your subscription"),
        "the Delete everything dialog no longer says the subscription continues"
    );
    assert!(
        confirm.contains("id=\"erase-manage\""),
        "the Delete everything dialog has no way to manage the subscription"
    );
    assert!(
        js_code().contains("$(\"erase-manage\").addEventListener(\"click\", onManage)"),
        "the dialog's Manage subscription button is not wired"
    );
}

/// ADR-086 white label: no vendor behind the account appears in anything the
/// desktop shows. Passes today; planted in §8.39 to prove it can fail.
#[test]
fn nothing_the_desktop_shows_names_a_vendor() {
    let shipped = format!("{APP_JS}\n{INDEX_HTML}").to_lowercase();
    for vendor in ["paddle", "clerk", "cloudflare", "stripe"] {
        assert!(
            !shipped.contains(vendor),
            "the desktop bundle names `{vendor}` (ADR-086)"
        );
    }
}

/// §8.38: *"a developer build never shows a sign-in screen."* A build with no
/// account settings answers `sign_in: false, locked: null`, so the lock never
/// shows; the panel and the banners must stay hidden too.
#[test]
fn a_build_without_sign_in_shows_no_account_screens() {
    let code = js_code();
    let functions = top_level_functions(&code);
    for name in ["renderAccountPanel", "renderBanners"] {
        assert!(
            js_function(&functions, name)
                .body
                .contains("if (!account.signIn"),
            "`{name}` shows account surfaces without checking the build has sign-in"
        );
    }
}

// ---------------------------------------------------------------------------
// Where the memories live (ADR-105 L-e)
//
// Structure and wording, like every guard in this file; the behaviour is
// driven in the browser harness (`MemoryVault-artifacts\ui-harness`).
// ---------------------------------------------------------------------------

/// L5's onboarding: the location step after the sign-in step (it is gated),
/// before the first gated work of the setup; "Continue" keeps the folder.
#[test]
fn the_location_step_comes_after_sign_in_and_before_the_rest_of_the_setup() {
    let code = js_code();
    let functions = top_level_functions(&code);
    assert!(
        html().contains("id=\"screen-location\""),
        "index.html has no location step"
    );
    assert!(
        js_function(&functions, "beginSetup")
            .body
            .contains("showScreen(\"location\")"),
        "an entitled computer's setup starts at the location step"
    );
    assert!(
        js_function(&functions, "routeAfterAccess")
            .body
            .contains("showScreen(store.get(\"mv_onboarded\", false) ? \"home\" : \"location\")"),
        "after signing in, the setup goes on at the location step"
    );
    assert!(
        js_function(&functions, "onLocationContinue")
            .body
            .contains("showScreen(\"connect\")"),
        "Continue keeps the folder and goes on"
    );
    assert!(code.contains("$(\"location-cta\").addEventListener(\"click\", onLocationContinue)"));
}

/// ADR-105 amendment 1 (L-f): a start that moves the memories serves the page
/// before it opens them, so the page asks `startup_state` and nothing else
/// until the start says ready, and only then asks the lock. If the question
/// itself fails it carries on as before; every gated command still asks.
#[test]
fn the_page_waits_for_the_start_before_it_asks_anything() {
    let code = js_code();
    let boot = code
        .split_once("document.addEventListener(\"DOMContentLoaded\", async () => {")
        .expect("the page boots from DOMContentLoaded, waiting")
        .1
        .split_once("});")
        .expect("the boot handler closes")
        .0;
    let init = boot.find("init();").expect("wires the page first");
    let waited = boot
        .find("await untilStarted();")
        .expect("waits for the start");
    let asked = boot.find("enterApp();").expect("then asks the lock");
    assert!(init < waited && waited < asked);

    let functions = top_level_functions(&code);
    let wait = &js_function(&functions, "untilStarted").body;
    assert!(wait.contains("await invoke(\"startup_state\")"));
    assert_eq!(
        wait.matches("invoke(").count(),
        1,
        "nothing but startup_state is asked while the start runs"
    );
    assert!(
        wait.contains("failed += 1;\n      if (failed >= STARTUP_TRIES) break;"),
        "a failed question is asked again before the page carries on"
    );
    assert!(code.contains("const STARTUP_TRIES = 20;"));
    assert!(wait.contains("answer.stage === \"ready\") break;"));
    assert!(wait.contains("showScreen(\"moving\")"));
    assert!(
        js_function(&functions, "showScreen")
            .body
            .contains("\"lock\", \"moving\"]"),
        "the moving screen is one of the screens"
    );
}

/// L-f: the screen shows the move's own progress and nothing made up: the
/// phase in words, the bar from the bytes (copying the first half, checking
/// the second), the sizes, and the folder, all set as text.
#[test]
fn the_moving_screen_shows_the_moves_own_progress() {
    let html = html();
    let screen = collect_between(&html, "id=\"screen-moving\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has the moving screen");
    for id in ["moving-phase", "moving-fill", "moving-amount"] {
        assert!(screen.contains(&format!("id=\"{id}\"")), "{id}");
    }
    assert!(screen.contains("role=\"progressbar\""));

    let code = js_code();
    let functions = top_level_functions(&code);
    let render = &js_function(&functions, "renderMoving").body;
    for fact in [
        "answer.total",
        "answer.done",
        "answer.phase === \"copying\"",
        "answer.phase === \"checking\"",
        "answer.phase === \"finishing\"",
        "answer.stage === \"opening\"",
        "answer.to",
    ] {
        assert!(render.contains(fact), "renderMoving does not read {fact}");
    }
    assert!(render.contains("percent = part * 50;"));
    assert!(render.contains("percent = 50 + part * 50;"));
    assert!(
        render.contains("Math.min(Number(answer.done) || 0, total)"),
        "the bar never runs past the total"
    );
    for el in ["moving-phase", "moving-amount"] {
        assert!(render.contains(&format!("$(\"{el}\").textContent =")));
    }
    assert!(
        !render.contains("innerHTML"),
        "the folder is the person's, shown as text"
    );
}

/// L-f's words, founder-approved (session 55: *"yes all good"*, shown
/// running in the browser preview). Pinned so an edit is a decision.
#[test]
fn the_moving_words_are_the_founders() {
    let both = format!("{}\n{}", html(), js_code());
    for words in [
        ">Moving your memories</h1>",
        "Getting ready to move them.",
        "`Copying them to ${answer.to || \"the new folder\"}.`",
        "Checking that every memory arrived safely.",
        "Almost done.",
        "Opening your memories.",
        "`${formatBytes(done)} of ${formatBytes(total)} copied`",
        "`${formatBytes(done)} of ${formatBytes(total)} checked`",
        // Shortened after L-f's review ("tries again" is not true of a
        // second attempt), and shown only before the switch.
        "Please keep Zaaheen open until this finishes. If it closes, your memories stay safe \
         where they were.</p>",
    ] {
        assert!(both.contains(words), "{words}");
    }
    let functions = top_level_functions(&js_code());
    let render = &js_function(&functions, "renderMoving").body;
    assert!(render.contains("[\"waiting\", \"copying\", \"checking\"].includes(answer.phase)"));
    assert!(render.contains("$(\"moving-note\").classList.toggle(\"hidden\", !beforeTheSwitch);"));
}

/// L-f: the bar's soft light and its easing move only a background and a
/// width, and less motion asked for turns both off.
#[test]
fn the_moving_bar_respects_reduced_motion() {
    let css = STYLES_CSS.replace("\r\n", "\n");
    let fill = collect_between(&css, ".moving-fill {", "\n}")
        .into_iter()
        .next()
        .expect("styles.css draws the bar");
    assert!(fill.contains("animation: mvShimmer"));
    assert!(fill.contains("transition: width"));
    assert!(
        css.contains(".moving-fill { transition: none; animation: none;"),
        "no reduced-motion form for the bar"
    );
}

/// The setup's "connect" step in plain words (founder's walk-through, session
/// 55: *"yes wording is good partner"*): "AI app" as the welcome says, the
/// tiles described for people, and where each app keeps its setting.
#[test]
fn the_connect_step_speaks_plainly() {
    let html = html();
    let step = collect_between(&html, "id=\"screen-connect\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has the connect step");
    assert!(step.contains("<h1>Connect your first AI app.</h1>"));
    assert!(step.contains("Pick the AI app you use, and we'll show you how to connect it."));
    assert!(step.contains(">I'll connect one later</button>"));
    let code = js_code();
    for words in [
        "name: \"Claude Desktop\", desc: \"The Claude app for your computer, in Chat and Cowork\"",
        "In Claude, open Settings, then Developer, then Edit Config. Add this to the file it \
         shows you, save it, then quit Claude and open it again:",
        // s82, founder: the desktop apps named so people know which one.
        "name: \"Cursor Desktop\", desc: \"AI code editor\"",
        "name: \"ChatGPT Desktop\", desc: \"The ChatGPT app for your computer, in Work and Codex\"",
        "name: \"Antigravity\", desc: \"Google's AI app and code editor\"",
        "name: \"Claude Code\", desc: \"Claude in your terminal\"",
        "name: \"Codex\", desc: \"OpenAI's coding assistant in your terminal\"",
        "name: \"Another app\", desc: \"Any AI app that can connect to Zaaheen\"",
    ] {
        assert!(code.contains(words), "{words}");
    }
    let tiles = collect_between(&code, "const AGENTS = [", "];")
        .into_iter()
        .next()
        .expect("app.js lists the tiles");
    for jargon in [
        "stdio",
        "MCP-compatible",
        "agentic",
        "CLI agent",
        "Introduce your first agent",
    ] {
        assert!(
            !step.contains(jargon) && !tiles.contains(jargon),
            "the connect step still says {jargon}"
        );
    }
}

/// ADR-106: "Connect it for me" only for an app with its own install route
/// (Claude Desktop and Cursor), and the page sends nothing but that app's
/// name. Each answer has its line (founder: *"wording is good go ahead"*).
/// s82: the button says what it does per app ("Save the extension" for
/// Claude), and after a save the same button shows the file (the separate
/// "Show the file" link is gone).
#[test]
fn connect_it_for_me_names_only_the_app() {
    let html = html();
    assert!(html
        .contains("<button id=\"connect-auto-btn\" class=\"btn-pill\">Connect it for me</button>"));
    assert!(!html.contains("connect-auto-show"));
    let code = js_code();
    for words in [
        "button: \"Save the extension\",",
        "saved_button: \"Show me the file\",",
        "button: \"Connect it for me\",",
    ] {
        assert!(code.contains(words), "{words}");
    }
    assert_eq!(
        code.matches(", connect: \"").count(),
        2,
        "Claude Desktop and Cursor have the button"
    );
    assert!(code.contains("snippet: SNIPPET_JSON, connect: \"cursor\" }"));
    assert!(code.contains("snippet: SNIPPET_JSON, connect: \"claude_desktop\" }"));
    assert!(code.contains("invoke(\"show_claude_extension\")"));
    for words in [
        "note: \"Zaaheen saves a small Claude extension, and Claude asks you to install it.\"",
        "asked: \"Claude should now be asking you to install Zaaheen. Click Install, and it's \
         connected.\"",
        "saved: \"Zaaheen saved the extension to your Downloads folder. In Claude, open Settings, \
         then Extensions, then Advanced settings, then Install Extension, and choose \
         \\\"Zaaheen for Claude.mcpb\\\".\"",
        "app_not_found: \"Zaaheen couldn't find Claude on this computer. If it's installed, you \
         can add the setting yourself below.\"",
    ] {
        assert!(code.contains(words), "{words}");
    }
    let functions = top_level_functions(&code);
    let ask = &js_function(&functions, "onConnectAuto").body;
    assert!(ask.contains("await invoke(\"connect_app\", { app: agent.connect })"));
    // The only other call shows the saved file; neither sends anything but
    // the app's name.
    assert!(ask.contains("invoke(\"show_claude_extension\")"));
    assert_eq!(ask.matches("invoke(").count(), 2);
    let saved = ask
        .find("if (state.connectSaved) {")
        .expect("a saved file is shown");
    let asked = ask.find("invoke(\"connect_app\"").expect("the ask");
    assert!(
        saved < asked,
        "after a save the button shows the file, not a second save"
    );
    let render = &js_function(&functions, "renderAgentCards").body;
    assert!(
        render.contains("state.connectSaved = false;")
            && render.contains("$(\"connect-auto-btn\").textContent = CONNECT_WORDS[auto].button;"),
        "choosing an app starts its button afresh"
    );
    assert!(code.contains("$(\"connect-auto-btn\").addEventListener(\"click\", onConnectAuto)"));
    for words in [
        // s82 live test: Cursor took about a minute to open and show its box.
        "note: \"Zaaheen opens Cursor, and Cursor asks you to install Zaaheen. It can take up to \
         a minute for Cursor to open and show its Install box, so please wait for it, then click \
         Install.\"",
        "waiting: \"Waiting for Cursor to open and show its Install box. This can take up to a \
         minute.\"",
        "asked: \"Cursor should now be showing its Install box. Click Install, and it's \
         connected. If nothing has appeared, switch to the Cursor window: the box may be behind \
         this one.\"",
        "app_not_found: \"Zaaheen couldn't find Cursor on this computer. If it's installed, you \
         can add the setting yourself below.\"",
        "could_not_open: \"Zaaheen couldn't open Cursor. You can add the setting yourself \
         below.\"",
    ] {
        assert!(code.contains(words), "{words}");
    }
}

/// Settings laid out like Claude's own (founder, session 55: *"our settings
/// page should be organized like this"*): the sections down the left, the
/// chosen one on the right, one row per setting. Every control the page had
/// is still there, each inside a section, so nothing was lost in the move.
#[test]
fn settings_has_sections_down_the_left_and_keeps_every_control() {
    let html = html();
    let settings = collect_between(&html, "id=\"tab-settings\"", "<div class=\"statusbar\">")
        .into_iter()
        .next()
        .expect("index.html has the Settings tab");
    let nav = collect_between(&settings, "<nav id=\"settings-nav\"", "</nav>")
        .into_iter()
        .next()
        .expect("Settings lists its sections");
    let pane = settings
        .split_once("</nav>")
        .expect("the list closes before the sections")
        .1;
    let sections = ["account", "memories", "about", "help"];
    for (section, label) in
        sections
            .iter()
            .zip(["Account", "Your memories", "About Zaaheen", "Help"])
    {
        assert!(
            nav.contains(&format!(
                "<button data-section=\"{section}\">{label}</button>"
            )),
            "the list has no {label}"
        );
        assert!(
            pane.contains(&format!("data-section=\"{section}\">")),
            "no {section} section on the right"
        );
    }
    for id in [
        "account-signout",
        "account-plans",
        "account-manage-btn",
        "account-cancel-btn",
        "account-paid",
        "settings-rows",
        "data-location",
        "move-reveal",
        "settings-move-host",
        "old-copy-forget",
        "export-memories",
        "erase-reveal",
        "erase-confirm-btn",
        "export-logs",
    ] {
        let at = settings
            .find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("Settings lost {id}"));
        let opened = settings[..at].matches("<section ").count();
        let closed = settings[..at].matches("</section>").count();
        assert_eq!(opened, closed + 1, "{id} is not inside a section");
    }
    let code = js_code();
    let functions = top_level_functions(&code);
    let draw = &js_function(&functions, "renderSettingsNav").body;
    assert!(draw.contains("state.settingsSection = account.signIn ? \"account\" : \"memories\""));
    assert!(
        js_function(&functions, "renderSettings")
            .body
            .contains("renderSettingsNav();"),
        "the sections are drawn when Settings opens"
    );
    assert!(
        js_function(&functions, "onBannerClick")
            .body
            .contains("state.settingsSection = \"account\";"),
        "Subscribe from a banner opens Settings on the account"
    );
    assert!(code.contains("$(\"settings-nav\").addEventListener(\"click\", onSettingsNav)"));
}

/// "Choose another folder…" sits right under the folder it would change,
/// inside the box, as a button, not a faint link at the foot of the page
/// (founder, session 55: *"it should be right below where we show the
/// current location so its easily located by user"*).
#[test]
fn choose_another_folder_is_right_under_the_folder() {
    let html = html();
    let step = collect_between(&html, "id=\"screen-location\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has the location step");
    let boxed = collect_between(&step, "<div class=\"location-box\">", "</div>")
        .into_iter()
        .next()
        .expect("the step shows the folder in a box");
    let folder_at = boxed
        .find("id=\"location-folder\"")
        .expect("the box shows the folder");
    let change_at = boxed
        .find("<button id=\"location-change\" class=\"btn-quiet\">Choose another folder…</button>")
        .expect("Choose another folder… is a button inside the box");
    assert!(folder_at < change_at, "the button comes under the folder");
    let foot = step
        .split_once("class=\"onboard-foot\"")
        .expect("the step has its foot")
        .1;
    assert!(
        !foot.contains("location-change"),
        "Choose another folder… is still at the foot of the page"
    );
    assert!(
        STYLES_CSS.contains(".location-screen.choosing #location-change { display: none; }"),
        "while a move is being confirmed, the button steps aside with Continue"
    );
}

/// A move is recorded only from the confirmation's own button — never from
/// the picker, and never without the folder having been checked first.
#[test]
fn a_move_is_asked_for_only_from_the_confirmation() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let moves: Vec<usize> = code
        .match_indices("invoke(\"location_move\"")
        .map(|(at, _)| at)
        .collect();
    assert_eq!(moves.len(), 1, "one place asks for a move");
    let go = js_function(&functions, "onMoveGo");
    assert!(go.start <= moves[0] && moves[0] < go.end);
    assert!(code.contains("$(\"move-go\").addEventListener(\"click\", onMoveGo)"));
    assert_eq!(
        code.matches("onMoveGo").count(),
        2,
        "onMoveGo is defined once and wired to its button once"
    );

    let choose = js_function(&functions, "chooseFolder");
    assert!(
        choose.body.contains("directory: true"),
        "the picker picks a folder"
    );
    assert_eq!(invoked_in(&choose.body), vec!["location_check".to_string()]);
    assert!(
        calls(&choose.body, "showMovePanel"),
        "a checked folder goes to the confirmation"
    );
}

/// ADR-105 L4.3: when the cloud check could not run, the person confirms
/// that no cloud app syncs the folder before the move can be asked for.
#[test]
fn a_folder_the_cloud_check_could_not_clear_needs_the_persons_word() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let show = js_function(&functions, "showMovePanel");
    assert!(show
        .body
        .contains("pending.notes.includes(\"cloud_unchecked\")"));
    assert!(show.body.contains("$(\"move-go\").disabled = unchecked;"));
    let go = js_function(&functions, "onMoveGo");
    let refused = go
        .body
        .find("pending.notes.includes(\"cloud_unchecked\") && !$(\"move-cloud-ok\").checked")
        .expect("onMoveGo checks the person's word");
    let asked = go.body.find("invoke(\"location_move\"").unwrap();
    assert!(refused < asked);
    assert!(html().contains("id=\"move-cloud-ok\""));
}

/// The restart a move needs does not lose the setup: it resumes at the
/// location step, which says what happened, and forgets the resume then.
#[test]
fn a_setup_interrupted_by_a_move_resumes_at_the_location_step() {
    let code = js_code();
    let functions = top_level_functions(&code);
    assert!(code.contains(
        "screen: store.get(\"mv_onboarded\", false) || store.get(RESUME_KEY, null) ? \"boot\" : \"welcome\","
    ));
    assert!(code.contains(
        "onboardSteps: store.get(RESUME_KEY, null) === \"with_sign_in\" ? ONBOARDING_WITH_SIGN_IN : ONBOARDING,"
    ));
    let go = js_function(&functions, "onMoveGo");
    let resume = go
        .body
        .find("store.set(RESUME_KEY,")
        .expect("a move during setup marks the resume");
    let asked = go.body.find("invoke(\"location_move\"").unwrap();
    assert!(resume < asked, "marked before the app restarts");
    assert!(
        js_function(&functions, "renderLocationStep")
            .body
            .contains("store.set(RESUME_KEY, null)"),
        "the location step clears the resume once it is shown"
    );
    assert!(
        calls(
            &js_function(&functions, "renderLocationStep").body,
            "outcomeLines"
        ),
        "the location step says what the restart did"
    );
}

/// Folders come from the file system and from the person: always text,
/// never markup (BRD §11.12's webview checklist).
#[test]
fn every_folder_the_location_screens_show_is_text() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let mut readers = 0;
    for f in &functions {
        let shows_a_folder = [".folder", ".target", ".from", "atStart.to", "move_waiting"]
            .iter()
            .any(|field| f.body.contains(field));
        if !shows_a_folder {
            continue;
        }
        readers += 1;
        for markup in ["innerHTML", "outerHTML", "insertAdjacentHTML"] {
            assert!(
                !f.body.contains(markup),
                "`{}` shows a folder and writes `{markup}`",
                f.name
            );
        }
    }
    assert!(
        readers >= 5,
        "found only {readers} functions showing a folder"
    );
}

/// Stopping the wait for an old copy asks first, in the app's own dialog.
#[test]
fn stopping_the_wait_for_an_old_copy_asks_first() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let forget = js_function(&functions, "onForgetOldCopy");
    let asked = forget
        .body
        .find("confirmAction(")
        .expect("the person is asked first");
    let done = forget
        .body
        .find("invoke(\"location_forget_old_copy\"")
        .expect("the wait is stopped here");
    assert!(asked < done);
    assert!(forget.body.contains("if (!ok) return;"));
    assert!(
        forget.body.contains("old.connected"),
        "only a copy whose drive can't be seen"
    );
}

/// The folder picker's permission is named, like the save dialog's, so a
/// narrower `dialog:default` upstream cannot silently break the screens.
#[test]
fn the_folder_picker_is_permitted_by_name() {
    assert!(CAPABILITIES_JSON.contains("\"dialog:allow-open\""));
}

/// ADR-105's own words for the notes (L4.3, L4.7, the USB note), as the
/// design wrote them, with the long dash made a full stop (founder, session
/// 54: *"remove the dashes from all pages"*).
#[test]
fn the_location_notes_are_the_designs_words() {
    for words in [
        "Memories on another drive only open on this computer, and only while that drive is \
         connected. AI apps can't reach them while it's out.",
        "Zaaheen couldn't check whether a cloud app syncs this folder. Make sure none does.",
        "This drive can't lock the folder to your Windows account. Your memories stay encrypted.",
    ] {
        assert!(APP_JS.contains(words), "{words}");
    }
}

/// The location screens' words, founder-approved 2026-09-22 (session 54:
/// *"yes all good"*; `VAULT-KEY-AND-LOCATION.md`, ADR-105 implementation
/// record, L-e). Pinned so an edit is a decision, not a drift.
const APPROVED_LOCATION_WORDING: &[&str] = &[
    // the setup's step
    "Where should Zaaheen keep your memories?",
    "They stay on this computer, encrypted. The usual place suits most people. You can change \
     this later in Settings.",
    "Choose another folder…",
    // the dashes removed with the new headline (founder, session 54), then
    // the step count dropped (founder, session 55: "yes drop the number")
    "A few short steps, about three minutes.",
    "A few short steps, about two minutes.",
    // before a move
    "Your memories will move to",
    "Zaaheen will close, move them, and open again by itself. With many memories this can take \
     a few minutes.",
    "Move them here",
    "No cloud app syncs this folder.",
    "Zaaheen is closing to move your memories. It opens again by itself once they're moved.",
    // refused folders (examples shown to the founder)
    "A cloud storage app syncs that folder, so your memories would leave this computer, and \
     syncing can damage them. Choose a folder that isn't synced.",
    "That folder belongs to Windows or to a program. Choose one of your own folders.",
    "There isn't enough free space there for your memories. Free up some space, or choose \
     another drive.",
    // after the restart
    "Your memories are now kept in ${atStart.to}.",
    "They're still where they were, safe and unchanged.",
    // Settings
    "Move my memories…",
    "Stop waiting for the old copy",
    "which isn't connected. Zaaheen removes it once that drive is back, and until then your \
     memories can't be moved again.",
    "If that drive is gone for good, you can stop waiting. If it turns up later, you can delete \
     that folder yourself. It's encrypted, and it only opens on this computer.",
];

#[test]
fn the_location_screens_say_what_the_founder_approved() {
    let shipped = format!("{APP_JS}\n{INDEX_HTML}").replace("\r\n", "\n");
    for line in APPROVED_LOCATION_WORDING {
        assert!(
            shipped.contains(line),
            "a founder-approved line is gone or has changed: {line:?}. Changing the \
             location screens' words is the founder's decision (ADR-105 L-e)."
        );
    }
}

/// The welcome screen's headline and subheading, founder-chosen 2026-09-22
/// (session 54: *"yes go with 1 and remove the dashes too"*), and no long
/// dash anywhere the welcome screen can show text: the markup, the checks it
/// replays, the recall-engine row and the hint under "Begin set up".
#[test]
fn the_welcome_screen_says_what_the_founder_chose_with_no_long_dash() {
    let html = html();
    let welcome = collect_between(&html, "id=\"screen-welcome\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has a welcome screen");
    assert!(welcome.contains(
        "<h1><span class=\"rise rise-1\">One memory for all your AI apps,</span> \
         <span class=\"rise rise-2\">kept safe on your computer.</span></h1>"
    ));
    assert!(welcome.contains(
        "Tell it something once, and every AI app you connect will remember it. It's \
         encrypted, and you decide who can read it."
    ));
    assert!(
        !welcome.contains("class=\"orb\""),
        "the black circle above the headline was removed"
    );
    assert!(
        welcome.contains("zaaheen-icon.png"),
        "the name with its icon"
    );

    let code = js_code();
    let checks = collect_between(&code, "const CHECK_DEFS = [", "];")
        .into_iter()
        .next()
        .expect("app.js lists the welcome checks in CHECK_DEFS");
    let functions = top_level_functions(&code);
    let mut shown = vec![welcome, checks];
    for name in ["renderEngineRow", "renderBeginState"] {
        shown.push(js_function(&functions, name).body.clone());
    }
    for text in &shown {
        assert!(
            !text.contains('\u{2014}') && !text.contains('\u{2013}'),
            "the welcome screen shows a long dash: {text}"
        );
    }
}

/// The hint under "Begin set up" names no number of steps (founder, session
/// 55: *"yes drop the number"*). The count depends on whether this computer
/// needs the sign-in step, which is known only after Begin; the number it
/// named went stale when the location step was added.
#[test]
fn the_welcome_hint_names_no_step_count() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let hint = js_function(&functions, "renderBeginState")
        .body
        .to_lowercase();
    assert!(hint.contains("a few short steps"), "{hint}");
    for n in [
        "two", "three", "four", "five", "six", "seven", "2", "3", "4", "5", "6", "7",
    ] {
        for form in [
            format!("{n} steps"),
            format!("{n} gentle steps"),
            format!("{n} short steps"),
        ] {
            assert!(!hint.contains(&form), "the hint counts the steps: {form}");
        }
    }
}

/// The welcome's entrance (founder, session 54) moves only transform and
/// opacity, and always ships with its reduced-motion form: somebody who has
/// asked their computer for less motion gets a fade with no movement.
#[test]
fn the_welcome_entrance_respects_reduced_motion() {
    let css = STYLES_CSS.replace("\r\n", "\n");
    let rise = collect_between(&css, "@keyframes mvRise {", "\n}")
        .into_iter()
        .next()
        .expect("styles.css defines the welcome's rise");
    for property in ["top:", "margin", "height", "width", "left:"] {
        assert!(!rise.contains(property), "mvRise animates {property}");
    }
    let reduced = collect_between(&css, "@media (prefers-reduced-motion: reduce) {", "\n}")
        .into_iter()
        .find(|block| block.contains(".welcome .rise"))
        .expect("the welcome's entrance has a reduced-motion form");
    assert!(reduced.contains("mvFadeOnly"));
    let fade = collect_between(&css, "@keyframes mvFadeOnly {", "\n}")
        .into_iter()
        .next()
        .expect("styles.css defines a fade with no movement");
    assert!(
        !fade.contains("transform"),
        "the reduced form must not move"
    );
    assert!(css.contains("--ease-out: cubic-bezier(0.23, 1, 0.32, 1);"));
}

/// Every screen carries the name with the app's own icon at the top (founder,
/// session 54: *"all pages should have zaaheen icon on top"*): the welcome,
/// every setup step and the lock screen, in the shared header; the home
/// screen, in its top bar.
#[test]
fn every_screen_shows_the_name_with_its_icon() {
    let html = html();
    for screen in [
        "welcome",
        "signin",
        "location",
        "connect",
        "maintenance",
        "memory",
        "lock",
    ] {
        let section = html
            .split_once(&format!("id=\"screen-{screen}\""))
            .unwrap_or_else(|| panic!("index.html has no {screen} screen"))
            .1
            .split("id=\"screen-")
            .next()
            .unwrap_or("");
        assert!(
            section.contains("class=\"screen-brand\"")
                && section.contains("src=\"zaaheen-icon.png\""),
            "the {screen} screen has no name and icon at the top"
        );
    }
    let home = html
        .split_once("id=\"screen-home\"")
        .expect("index.html has a home screen")
        .1;
    assert!(
        home.contains("class=\"brand-icon\""),
        "the home screen's top bar has no icon"
    );
    assert!(
        !html.contains("class=\"orb\"") && !html.contains("class=\"dot\""),
        "the old black marks are back"
    );
}

/// §8.41: the setup's sign-in step and the signed-out lock screen both offer
/// "Create an account" and "Sign in"; both run the one sign-in, naming only
/// which page opens first, and neither passes an address.
#[test]
fn both_pages_are_offered_and_run_the_one_sign_in() {
    let html = html();
    let step = html
        .split_once("id=\"screen-signin\"")
        .expect("index.html has the sign-in step")
        .1
        .split("id=\"screen-")
        .next()
        .unwrap_or("");
    let lock = html
        .split_once("id=\"lock-signin\"")
        .expect("the lock screen has its sign-in actions")
        .1
        .split("id=\"lock-subscribe\"")
        .next()
        .unwrap_or("");
    for (place, section, up, inn) in [
        ("the setup's step", step, "signup-btn", "signin-btn"),
        (
            "the lock screen",
            lock,
            "lock-signup-btn",
            "lock-signin-btn",
        ),
    ] {
        assert!(
            section.contains(&format!("id=\"{up}\""))
                && section.contains(">Create an account</button>"),
            "{place} has no Create an account button"
        );
        assert!(
            section.contains(&format!("id=\"{inn}\"")) && section.contains(">Sign in</button>"),
            "{place} has no Sign in button"
        );
        // Same colour, same width (founder, session 55: "both in same
        // color like black .. this will keep them same size").
        for id in [up, inn] {
            assert!(
                section.contains(&format!("id=\"{id}\" class=\"btn-pill\"")),
                "{place}: {id} does not look like its partner"
            );
        }
    }
    let css = STYLES_CSS.replace("\r\n", "\n");
    let choices = collect_between(&css, ".signin-choices {", "}")
        .into_iter()
        .next()
        .expect("styles.css lays out the two sign-in buttons");
    assert!(
        choices.contains("grid-auto-columns: 1fr"),
        "the two sign-in buttons are not the same width: {choices}"
    );

    let code = js_code();
    for wiring in [
        "$(\"signin-btn\").addEventListener(\"click\", onSignIn)",
        "$(\"signup-btn\").addEventListener(\"click\", onSignUp)",
        "$(\"lock-signin-btn\").addEventListener(\"click\", onSignIn)",
        "$(\"lock-signup-btn\").addEventListener(\"click\", onSignUp)",
    ] {
        assert!(code.contains(wiring), "not wired: {wiring}");
    }
    let functions = top_level_functions(&code);
    assert!(js_function(&functions, "onSignIn")
        .body
        .contains("beginAccount(\"sign_in\")"));
    assert!(js_function(&functions, "onSignUp")
        .body
        .contains("beginAccount(\"sign_up\")"));
    let begin = js_function(&functions, "beginAccount");
    assert!(
        begin
            .body
            .contains("invoke(\"account_sign_in\", { entry })"),
        "the choice is the only thing sent"
    );
    assert_eq!(
        code.matches("invoke(\"account_sign_in\"").count(),
        1,
        "one place starts a sign-in"
    );
}

/// s115 tech-debt item 6: a sign-in waiting on the browser can be cancelled
/// from both screens, the button shows only while it waits, and a cancel is
/// not reported as a failure.
#[test]
fn a_sign_in_waiting_on_the_browser_can_be_cancelled() {
    let code = js_code();
    for id in ["signin-cancel", "lock-signin-cancel"] {
        assert!(
            INDEX_HTML.contains(&format!(
                "<button id=\"{id}\" class=\"btn-quiet hidden\">Cancel</button>"
            )),
            "{id} is in the markup, hidden until a sign-in waits"
        );
        assert!(
            code.contains(&format!(
                "$(\"{id}\").addEventListener(\"click\", onCancelSignIn)"
            )),
            "{id} is wired"
        );
    }
    let functions = top_level_functions(&code);
    let begin = &js_function(&functions, "beginAccount").body;
    assert!(begin.contains("cancel.classList.remove(\"hidden\")"));
    assert!(begin.contains("cancel.classList.add(\"hidden\")"));
    assert!(begin.contains("account.signInCancelled ? \"\" : String(err)"));
    assert!(js_function(&functions, "onCancelSignIn")
        .body
        .contains("invoke(\"account_cancel_sign_in\")"));
}

/// No screen shows a long dash (founder, session 54: *"remove the dashes
/// from all pages"*, so the app does not read as machine-written): not the
/// markup outside its comments, not any string the screen code can show, and
/// not the titles of the startup dialogs.
#[test]
fn no_screen_shows_a_long_dash() {
    let dashes = ['\u{2014}', '\u{2013}'];
    // The markup, without its `<!-- -->` notes.
    let mut shown = String::new();
    for (i, part) in html().split("<!--").enumerate() {
        let text = if i == 0 {
            part
        } else {
            part.split_once("-->").map_or("", |(_, rest)| rest)
        };
        shown.push_str(text);
    }
    for entity in ["&mdash;", "&ndash;"] {
        assert!(!shown.contains(entity), "index.html shows {entity}");
    }
    for (n, line) in shown.lines().enumerate() {
        assert!(
            !line.contains(&dashes[..]),
            "index.html shows a long dash (markup line {n}): {}",
            line.trim()
        );
    }
    // The screen code without its `//` notes; no `/* */` note may hold one either.
    for line in js_code().lines() {
        assert!(
            !line.contains(&dashes[..]),
            "app.js can show a long dash: {}",
            line.trim()
        );
    }
    for title in MAIN_RS
        .lines()
        .filter(|l| l.trim_start().starts_with("\"Zaaheen"))
    {
        assert!(
            !title.contains(&dashes[..]),
            "a startup dialog title: {}",
            title.trim()
        );
    }
}

/// The setup's last wait shows on the screen that is waiting (session 58).
/// The nightly tidy-up (page 6) is the last setup step, so "Finish setup" is
/// what holds for the recall engine. The wait was still written to the first
/// memory's hidden error line, so page 6 showed no progress, and every
/// progress event re-enabled "Keep this memory" over an empty box.
#[test]
fn the_setups_last_wait_shows_on_the_screen_that_waits() {
    let html = html();
    let step = collect_between(&html, "id=\"screen-maintenance\"", "<!-- =====")
        .into_iter()
        .next()
        .expect("index.html has the tidy-up step");
    assert!(
        step.contains("id=\"maint-onboard-wait\""),
        "the tidy-up step has a line for the wait"
    );

    let code = js_code();
    let functions = top_level_functions(&code);
    let wait = &js_function(&functions, "renderFinishWait").body;
    assert_eq!(
        wait.lines().nth(1).map(str::trim),
        Some("if (!engineFetch.waiting) return;"),
        "nothing on any screen changes while nobody is waiting"
    );
    assert!(
        wait.contains("$(\"maint-onboard-wait\")"),
        "the wait is shown on the tidy-up step"
    );
    assert!(
        wait.contains("$(\"maint-onboard-cta\")"),
        "Finish setup is held while it waits"
    );
    for first_memory in ["mem-save", "mem-skip", "mem-err"] {
        assert!(
            !wait.contains(first_memory),
            "the wait reaches into the first memory's {first_memory}"
        );
    }
    let finish = &js_function(&functions, "finishOnboarding").body;
    assert!(
        finish.contains("$(\"maint-onboard-wait\")"),
        "a failed wait is reported on the tidy-up step"
    );
    assert!(
        !finish.contains("mem-err"),
        "a failed wait is reported on a screen nobody can see"
    );
}

/// "Connect it for me" from the Agents tab too (session 59). Only setup step
/// 2 had it, so somebody who skipped connecting there, or came back later,
/// found raw settings text and no button. Both places now use ONE picker,
/// moved between them as the move panel is between setup and Settings.
#[test]
fn the_agents_tab_offers_the_same_picker_as_setup() {
    let html = html();
    let picker = html.find("id=\"connect-picker\"").expect("one app picker");
    assert_eq!(html.matches("id=\"agent-grid\"").count(), 1, "one grid");
    assert_eq!(
        html.matches("id=\"connect-auto-btn\"").count(),
        1,
        "one button"
    );
    let setup_host = html
        .find("id=\"setup-connect-host\"")
        .expect("its setup place");
    assert!(setup_host < picker, "the picker starts in the setup step");
    // Session 64: laid out like Settings, the picker always shown, with
    // "Connected apps" first on its left (no "+ Connect an AI app" toggle).
    assert!(html.contains("<div id=\"agents-connect-host\" class=\"agents-connect-host\"></div>"));
    let connected = html
        .find("id=\"connected-view\"")
        .expect("the connected apps' view");
    assert!(
        picker < connected && connected < html.find("id=\"connect-empty\"").unwrap(),
        "inside the picker's right side"
    );
    assert!(!html.contains("+ Connect an AI app"));
    for gone in [
        "id=\"agents-panel\"",
        "id=\"agents-snippet\"",
        "id=\"copy-agents-snippet\"",
        "Add this to your agent's MCP config",
    ] {
        assert!(
            !html.contains(gone),
            "the old raw-settings panel is gone: {gone}"
        );
    }

    let code = js_code();
    let functions = top_level_functions(&code);
    let show = &js_function(&functions, "showScreen").body;
    assert!(
        show.contains("if (name === \"connect\") placeConnectPicker(\"setup-connect-host\");"),
        "every way into setup step 2 takes the picker back"
    );
    let open = &js_function(&functions, "renderAgentsConnect").body;
    assert!(open.contains("placeConnectPicker(\"agents-connect-host\");"));
    assert!(open.contains("renderAgentCards();"));
    let cards = &js_function(&functions, "renderAgentCards").body;
    assert!(
        cards.contains("data-i=\"connected\">Connected apps</button>")
            && cards.contains("const showConnected = onAgentsTab && state.agentPicked === null;"),
        "the Agents tab's list opens with Connected apps"
    );
    assert!(!code.contains("connect-panel-label"));
    assert!(!code.contains("copy-agents-snippet"));
}

/// The apps with no install route get exact steps, as tested live on
/// 2026-09-24: ChatGPT's own form (the command and its two arguments apart:
/// the whole line in "Arguments" fails), Antigravity's file by its full path
/// (its own assistant named the wrong file), Claude Code's documented command.
#[test]
fn apps_without_an_install_route_get_exact_steps() {
    let code = js_code();
    for words in [
        // s82, founder's live test: the menus moved, every field in its own
        // numbered copy box in the order it is filled, and a space typed
        // before the command stopped it starting (Windows error 123).
        "hint: \"1. In ChatGPT Desktop, open Settings, then Plugins at the top, and choose MCP. \
         Open the drop-down in the top right corner and choose Add MCP server.\"",
        "{ label: \"2. Name\", command: \"Zaaheen\" },",
        "{ label: \"3. Command: paste it exactly, with no space before it\", command: (c) => c },",
        "{ label: \"4. Arguments: type mcp in the first box\", command: \"mcp\" },",
        "{ label: \"5. Click + to add a second box, and type serve in it\", command: \"serve\" },",
        "ChatGPT's Chat mode can't connect to apps on your computer.\", snippet: null }",
        // Session 64: each line to type in its own copy box.
        "{ label: \"Antigravity app\", command: \"notepad %USERPROFILE%\\\\.gemini\\\\config\\\\mcp_config.json\" }",
        "{ label: \"Antigravity IDE\", command: \"notepad %USERPROFILE%\\\\.gemini\\\\antigravity\\\\mcp_config.json\" }",
        "If the file already lists other apps, add the zaaheen part next to them.",
        // A box holds fixed text or this computer's own command.
        "copyText(openerCommand(opener), button)",
        "return typeof o.command === \"function\" ? o.command(state.serverCommand) : o.command;",
        "close Antigravity fully and open it again",
        "`claude mcp add --transport stdio --scope user zaaheen -- ${command === SHORT_NAME \
         ? command : `\"${command}\"`} mcp serve`",
    ] {
        assert!(code.contains(words), "{words}");
    }
    assert!(
        !code.contains("settings.json"),
        "Antigravity's settings file is mcp_config.json"
    );
}

/// "Run now" says it finished and the words stay (session 64: a "Done ✓"
/// cleared after 3 s was missed after a few minutes' wait).
#[test]
fn run_now_says_it_finished_and_the_words_stay() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let run = &js_function(&functions, "runMaintenanceNow").body;
    assert!(run.contains("note.textContent = \"Done. Your memories are tidied up.\""));
    assert!(
        !run.contains("setTimeout"),
        "the outcome is not cleared on a timer"
    );
}

/// The Agents tab and the footer tell the truth (session 59; designed in
/// session 36): they list the AI apps actually connected, from the keeper's
/// list, not the HTTP daemon's access keys that nobody on the desktop path
/// has. App names are self-declared by other programs, so every one is
/// escaped before it reaches the page.
#[test]
fn the_agents_tab_lists_the_apps_actually_connected() {
    let html = html();
    for words in [
        "<div class=\"headline\">Your AI apps.</div>",
        "No AI app has connected yet. Choose yours on the left to connect it.",
        "<div id=\"agent-keys\" class=\"hidden\">",
        "<div class=\"rows-label\">Access keys</div>",
    ] {
        assert!(html.contains(words), "{words}");
    }
    assert!(!html.contains("No agents connected yet."));

    let code = js_code();
    let functions = top_level_functions(&code);
    let refresh = &js_function(&functions, "refreshConnectedApps").body;
    assert!(refresh.contains("await invoke(\"list_connected_apps\")"));
    let rows = &js_function(&functions, "renderConnectedApps").body;
    assert!(
        rows.contains("${esc(name)}") && refresh.contains("rememberApps(state.connectedApps)"),
        "names are escaped"
    );
    assert!(rows.contains("active now") && rows.contains("last used ${relTime(seen)}"));
    // Session 64: the apps ever seen, so a tidy-up (a new keeper, an empty
    // live list) no longer reads as "no AI app connected".
    let remember = &js_function(&functions, "rememberApps").body;
    assert!(
        remember.contains("friendlyAppName(a.name)")
            && remember.contains("store.set(KNOWN_APPS_KEY, known)")
    );
    // s86: through forgetThisComputer (pinned in its own test).
    let erase = &js_function(&functions, "eraseEverything").body;
    assert!(
        erase.contains("forgetThisComputer();")
            && js_function(&functions, "forgetThisComputer")
                .body
                .contains("store.set(KNOWN_APPS_KEY, {})"),
        "Delete everything forgets them"
    );
    let footer = &js_function(&functions, "renderFooter").body;
    assert!(footer.contains("Object.keys(knownApps()).length"));
    assert!(footer.contains("\"no AI app connected yet\""));
    assert!(!code.contains("no AI app connected right now"));
    assert!(!code.contains("mcp · stdio"), "no jargon");
    let names = &js_function(&functions, "friendlyAppName").body;
    for (raw, shown) in [
        ("claude", "\"Claude\""),
        ("cursor", "\"Cursor\""),
        ("chatgpt", "\"ChatGPT\""),
        ("antigravity", "\"Antigravity\""),
    ] {
        assert!(
            names.contains(raw) && names.contains(shown),
            "{raw} -> {shown}"
        );
    }
}

// ---------------------------------------------------------------------------
// ADR-108 (D4): the desktop is a client of the keeper
// ---------------------------------------------------------------------------

/// Every code the keeper link can return has a plain line (founder-approved,
/// session 60); a code with no line would show the person the raw code.
#[test]
fn every_keeper_link_code_has_a_plain_line_in_the_app() {
    for code in vault_tauri::link::ALL_CODES {
        assert!(
            APP_JS.contains(&format!("case \"{code}\":")),
            "{code} has no plain line in the desktop bundle"
        );
    }
}

/// The catch-up at launch never takes the vault from anyone: it asks for the
/// waiting run. "Run now" is the only call that takes over, and it is a plain
/// call (review B-S4: the argument is optional, so the old call stays valid).
#[test]
fn only_the_catch_up_asks_for_the_waiting_run() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let catch_up = js_function(&functions, "catchUpMaintenanceIfDue");
    assert!(catch_up
        .body
        .contains("invoke(\"run_maintenance_now\", { catchUp: true })"));
    assert_eq!(
        code.matches("{ catchUp: true }").count(),
        1,
        "only the catch-up waits"
    );
    assert!(code.contains("await invoke(\"run_maintenance_now\");"));
}

/// Founder, s78: ticking "Keep my vault tidy automatically" saves at once,
/// with its own note; "Save schedule" stays for the time. A failed save
/// puts the box back.
#[test]
fn ticking_the_consolidation_box_saves_it_at_once() {
    let code = js_code();
    assert!(code.contains("$(\"maint-enabled\").addEventListener(\"change\", onMaintToggle);"));
    assert!(
        code.contains("$(\"maint-save\").addEventListener(\"click\", () => saveMaintenance());")
    );
    let functions = top_level_functions(&code);
    assert!(js_function(&functions, "onMaintToggle")
        .body
        .contains("saveMaintenance(\"maint-toggle-note\")"));
    assert!(js_function(&functions, "saveMaintenance")
        .body
        .contains("$(\"maint-enabled\").checked = !enabled;"));
    assert!(INDEX_HTML.contains("<span id=\"maint-toggle-note\" class=\"maint-save-note\"></span>"));
}

/// A14 (s78): a long "Opening" on a Mac says to look for the keychain box,
/// which can hide behind the window; Windows keeps its plain line.
#[test]
fn a_long_wait_on_a_mac_points_at_the_keychain_box() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let line = js_function(&functions, "linkLine");
    assert!(line
        .body
        .contains("if (IS_MAC && waitedMs >= KEYCHAIN_HINT_AFTER_MS)"));
    assert!(line.body.contains(
        "If your Mac asks whether Zaaheen may use its keychain, choose Always Allow. The box may be behind this window."
    ));
    assert!(line.body.contains("return \"Opening your memories…\";"));
    assert!(js_function(&functions, "watchLink")
        .body
        .contains("linkLine(s, Date.now() - started)"));
}

/// B6 (s78): a newer version shows one notice, and its button opens our own
/// getting-started page from the app's closed list, never an address the
/// account service sent.
#[test]
fn a_newer_version_shows_one_notice_that_opens_our_own_page() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let lines = js_function(&functions, "bannerLines");
    // Since 0.3.8 (ADR-116) a verified update waiting to install replaces it.
    assert!(lines
        .body
        .contains("if (view.update_available && !updates.ready)"));
    assert!(lines
        .body
        .contains("\"A new version of Zaaheen is available.\", action: \"download_update\""));
    let click = js_function(&functions, "onBannerClick");
    assert!(click
        .body
        .contains("invoke(\"open_document\", { doc: \"getting-started\" })"));
    assert!(
        !code.contains("latest_version"),
        "the page never sees a version or address from the service"
    );
}

/// ADR-116 (s115): "Zaaheen 0.3.9 is ready. [Restart to update]" (founder-
/// approved wording) shows only when the app reports a verified update, on
/// the banner and on the lock screen, and the click asks the app to install;
/// the page never names an address or a file.
#[test]
fn a_verified_update_offers_restart_to_update_everywhere() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let lines = js_function(&functions, "updateLines");
    assert!(lines.body.contains("if (updates.ready && updates.version)"));
    assert!(lines.body.contains(
        "text: `Zaaheen ${updates.version} is ready.`, action: \"restart_to_update\", label: \"Restart to update\""
    ));
    let refresh = js_function(&functions, "refreshUpdateStatus");
    assert!(refresh.body.contains("invoke(\"update_status\")"));
    assert!(refresh
        .body
        .contains("status.ready === true && typeof status.version === \"string\""));
    let render = js_function(&functions, "renderBanners");
    assert!(render.body.contains("$(\"lock-update\")"));
    assert!(render.body.contains("...updateLines()"));
    let click = js_function(&functions, "onBannerClick");
    assert!(click.body.contains("restartToUpdate(button)"));
    let restart = js_function(&functions, "restartToUpdate");
    assert!(restart.body.contains("invoke(\"restart_to_update\")"));
    assert!(code.contains(
        "\"Zaaheen is tidying up your memories right now. Please try again in a few minutes.\""
    ));
    assert!(code.contains("$(\"lock-update\").addEventListener(\"click\", onBannerClick);"));
    assert!(
        !code.contains("dl.zaaheen.com"),
        "the page never names the update address; the app holds it"
    );
}

/// B1-B4 (s78): the Mac says its own names, chosen once from the webview's
/// user agent; the Windows words above stay pinned as they were.
#[test]
fn the_mac_gets_its_own_names() {
    let code = js_code();
    assert!(code.contains("const IS_MAC = /Macintosh/.test(navigator.userAgent);"));
    for words in [
        "IS_MAC ? \"your Mac's keychain\" : \"Windows Credential Manager\"",
        "`AES-256 · key in ${KEY_STORE}`",
        "\"That folder belongs to macOS or to an app. Choose one of your own folders.\"",
        "\"This drive can't lock the folder to your Mac user account. Your memories stay encrypted.\"",
        "open -e ~/.gemini/config/mcp_config.json",
        "open -e ~/.gemini/antigravity/mcp_config.json",
        "const unit = IS_MAC ? 1000 : 1024;",
    ] {
        assert!(code.contains(words), "{words}");
    }
}

/// A consolidation engine download that broke off starts again at the next
/// launch when consolidation is on (s78: on the test Mac it never came back).
#[test]
fn a_broken_off_engine_download_starts_again_at_launch() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let catch_up = js_function(&functions, "catchUpMaintenanceIfDue");
    assert!(calls(&catch_up.body, "startMaintenanceFetch"));
    let enabled_check = catch_up
        .body
        .find("if (!view.enabled)")
        .expect("the catch-up checks consolidation is on");
    let fetch = catch_up
        .body
        .find("startMaintenanceFetch")
        .expect("the catch-up starts the download");
    assert!(
        enabled_check < fetch,
        "only a person who turned consolidation on gets the download"
    );
}

/// The link's state is watched from the home screen only: the welcome, lock
/// and sign-in screens never wait for the background part (ADR-108 D6).
#[test]
fn the_link_is_watched_from_the_home_screen_only() {
    let code = js_code();
    let functions = top_level_functions(&code);
    assert!(calls(
        &js_function(&functions, "renderHome").body,
        "watchLink"
    ));
    assert_eq!(
        code.matches("invoke(\"link_state\")").count(),
        1,
        "one place asks"
    );
    for screen in ["init", "showLock", "enterApp", "untilStarted"] {
        assert!(
            !calls(&js_function(&functions, screen).body, "watchLink"),
            "{screen} waits for the background part"
        );
    }
    let watch = js_function(&functions, "watchLink");
    assert!(watch
        .body
        .contains("s.state === \"serving\" || s.state === \"failed\""));
}

/// The opening line is the founder-approved one, shown while connecting.
#[test]
fn the_opening_line_is_the_approved_one() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let line = js_function(&functions, "linkLine");
    assert!(line.body.contains("\"Opening your memories…\""));
    assert!(INDEX_HTML.contains("id=\"link-notice\""));
}

// ---- Delete my account (ADR-112, ACCOUNT-DELETION-DESIGN D1/D2) -------------

/// D2: the dialog says what happens, in the design's words, and offers the
/// download first; DELETE typed is checked before the command is invoked,
/// as for Delete everything.
#[test]
fn delete_my_account_says_what_happens_and_is_gated_behind_delete_typed() {
    let html = html();
    let dialog = html
        .split_once("id=\"delete-account-overlay\"")
        .expect("index.html has the Delete my account dialog")
        .1;
    for words in [
        // s86 (H17, founder-approved): ALL the memories on this computer,
        // whichever account saved them; and the keep-my-memories way out.
        "Delete my account deletes <strong>all</strong> the memories on this computer. They are \
         kept here, not in your account, so this includes memories saved while signed in with \
         any account. Then a page opens where you confirm deleting your Zaaheen account.",
        "<strong>To delete only your account and keep your memories,</strong> use the page at \
         <span class=\"support-email\">account.zaaheen.com/delete-account</span> instead.",
        "Deleting the account cancels any subscription straight away, with no refund of \
         the time left. Coaching bookings are kept separately.",
        "Want a copy first?",
        "id=\"delete-account-export\"",
        "id=\"delete-account-phrase\"",
        "id=\"delete-account-go\" class=\"btn-danger\" disabled",
    ] {
        assert!(dialog.contains(words), "the dialog is missing {words:?}");
    }

    let code = js_code();
    let functions = top_level_functions(&code);
    let start = &js_function(&functions, "deleteAccountStart").body;
    let guard = start
        .find("if ($(\"delete-account-phrase\").value !== DELETE_ACCOUNT_PHRASE) return;")
        .expect("deleteAccountStart early-returns unless DELETE was typed");
    let call = start
        .find("invoke(\"delete_account_start\")")
        .expect("deleteAccountStart invokes the command");
    assert!(
        guard < call,
        "the phrase check must come before the command"
    );
    assert!(code.contains("const DELETE_ACCOUNT_PHRASE = \"DELETE\";"));
    assert!(calls(
        &js_function(&functions, "onDeleteAccountExport").body,
        "exportMemories"
    ));
}

/// D1: the button is in Settings > Account and in the lock screen's foot,
/// so it is on every lock screen whatever the reason.
#[test]
fn delete_my_account_is_in_settings_and_on_every_lock_screen() {
    let html = html();
    let account = html
        .split_once("id=\"account-section\"")
        .expect("Settings has an Account section")
        .1
        .split_once("</section>")
        .expect("the section closes")
        .0;
    assert!(account.contains("id=\"account-delete-btn\""));
    let foot = html
        .split_once("class=\"lock-foot\"")
        .expect("the lock screen has a foot")
        .1;
    assert!(foot.contains("id=\"lock-delete\""));

    let code = js_code();
    assert!(
        code.contains("$(\"account-delete-btn\").addEventListener(\"click\", openDeleteAccount)")
    );
    assert!(code.contains("$(\"lock-delete\").addEventListener(\"click\", openDeleteAccount)"));
    let functions = top_level_functions(&code);
    assert!(
        !js_function(&functions, "renderLock")
            .body
            .contains("lock-delete"),
        "renderLock must not hide Delete my account for any reason"
    );
}

/// s86 (H19): every "Close Zaaheen" silently did nothing on the founder's
/// laptop. `core:default` does not include closing a window, so close() was
/// refused, and an un-awaited promise's refusal escapes try/catch. The lock
/// screen and Delete everything both depend on it.
#[test]
fn the_app_may_close_its_window_and_waits_for_the_answer() {
    assert!(
        CAPABILITIES_JSON.contains("\"core:window:allow-close\""),
        "without core:window:allow-close every Close Zaaheen is refused"
    );
    let code = js_code();
    let functions = top_level_functions(&code);
    let close = &js_function(&functions, "closeAppWindow").body;
    assert!(close.contains("await window.__TAURI__.window.getCurrentWindow().close();"));
    assert!(close.contains("catch (err)"));
    assert!(calls(
        &js_function(&functions, "onCloseApp").body,
        "closeAppWindow"
    ));
    assert!(js_function(&functions, "eraseEverything")
        .body
        .contains("setTimeout(closeAppWindow, 2500);"));
    // The only place close() is called: one way to close, one place to await it.
    assert_eq!(code.matches("getCurrentWindow().close()").count(), 1);
    assert!(code.contains("$(\"lock-close-btn\").addEventListener(\"click\", onCloseApp)"));
}

/// s86 (H16 + H19): after either delete the computer is a new install, so
/// the next start is the welcome and the whole setup (which recreates the
/// nightly tidy-up). Done on the delete-account finish panel starts it now.
#[test]
fn after_a_delete_the_app_starts_again_as_a_new_install() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let forget = &js_function(&functions, "forgetThisComputer").body;
    for line in [
        "store.set(\"mv_onboarded\", false);",
        "store.set(RESUME_KEY, null);",
        "store.set(KNOWN_APPS_KEY, {});",
        "store.set(\"mv_agents\", []);",
    ] {
        assert!(
            forget.contains(line),
            "forgetThisComputer is missing {line:?}"
        );
    }
    // Only after the command succeeded: a failed erasure returns earlier and
    // keeps everything (the memories are still there).
    for (name, command) in [
        ("eraseEverything", "invoke(\"erase_everything\")"),
        ("deleteAccountStart", "invoke(\"delete_account_start\")"),
    ] {
        let body = &js_function(&functions, name).body;
        let invoked = body.find(command).expect("the command is invoked");
        let failed = body[invoked..]
            .find("return;")
            .expect("the failure path returns")
            + invoked;
        let forgot = body
            .find("forgetThisComputer();")
            .expect("forgets after success");
        assert!(
            forgot > failed,
            "{name} must forget only after the failure path returned"
        );
    }
    let html = html();
    assert!(
        html.contains("<button id=\"delete-account-finished\" class=\"btn-ghost\">Done</button>")
    );
    assert!(!html.contains("delete-account-close"));
    // s86 (H18): Edge's history showed the delete page open in four tabs;
    // focus on "Open the page again" made one more a keypress away.
    assert!(js_function(&functions, "deleteAccountStart")
        .body
        .contains("$(\"delete-account-finished\").focus();"));
    assert!(!code.contains("$(\"delete-account-reopen\").focus()"));
    assert!(js_function(&functions, "onDeleteAccountFinished")
        .body
        .contains("location.reload();"));
    assert!(code.contains(
        "$(\"delete-account-finished\").addEventListener(\"click\", onDeleteAccountFinished)"
    ));
    // A start with mv_onboarded false is the welcome.
    assert!(code.contains(
        "screen: store.get(\"mv_onboarded\", false) || store.get(RESUME_KEY, null) ? \"boot\" : \"welcome\","
    ));
}

/// D2: this path never closes the window by itself. It shows the page's
/// address as text, says so when the browser did not open, and offers to
/// open it again (a command that takes no URL).
#[test]
fn delete_my_account_never_auto_closes_and_shows_the_address() {
    let code = js_code();
    let functions = top_level_functions(&code);
    for name in [
        "openDeleteAccount",
        "closeDeleteAccount",
        "deleteAccountStart",
        "onDeleteAccountReopen",
    ] {
        let body = &js_function(&functions, name).body;
        for banned in ["setTimeout", "setInterval", ".close()", "onCloseApp"] {
            assert!(!body.contains(banned), "{name} contains `{banned}`");
        }
    }
    let start = &js_function(&functions, "deleteAccountStart").body;
    assert!(start.contains("$(\"delete-account-page\").textContent ="));
    assert!(start.contains("\"Your browser did not open, so go to the address below to finish.\""));
    assert!(start.contains("\"Finish on the page that just opened.\""));
    assert!(js_function(&functions, "closeDeleteAccount")
        .body
        .contains("if (deleteAccountDone) return;"));
    // s82: Escape does not hide a delete at work.
    assert!(js_function(&functions, "closeDeleteAccount")
        .body
        .contains("if ($(\"delete-account-cancel\").disabled) return;"));
    assert!(js_function(&functions, "onDeleteAccountReopen")
        .body
        .contains("invoke(\"delete_account_open\")"));
    assert!(
        !code.contains("invoke(\"delete_account_open\", "),
        "no argument, ever"
    );
    assert!(
        !code.contains("invoke(\"delete_account_start\", "),
        "no argument, ever"
    );
}

// ---------------------------------------------------------------------------
// Settings > Documents (founder, session 69; ADR-SEC-036)
// ---------------------------------------------------------------------------

/// The website's list of guides and policies, which the app's list must match.
const SITE_TS: &str = include_str!("../../../site/src/data/site.ts");

/// The `data-doc` names in Settings > Documents, in screen order.
fn documents_on_screen() -> Vec<&'static str> {
    INDEX_HTML
        .split("data-doc=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// Every link on the screen names a listed document, each once, in the
/// app's own order: a link the app has no address for would do nothing, and
/// a listed document with no link would be unreachable.
#[test]
fn settings_documents_shows_exactly_the_listed_documents() {
    use vault_app::external_link::Document;
    let names = documents_on_screen();
    let docs: Vec<Document> = names
        .iter()
        .map(|name| {
            serde_json::from_value(serde_json::json!(name))
                .unwrap_or_else(|_| panic!("data-doc=\"{name}\" is not a listed document"))
        })
        .collect();
    assert_eq!(docs, Document::ALL.to_vec());
}

/// The app's addresses are pages the website builds: each guide is a
/// `DOCS_SECTIONS` id, each policy a `POLICIES` path (`site/src/data/site.ts`).
#[test]
fn every_document_is_a_page_the_website_has() {
    use vault_app::external_link::Document;
    // Only inside the two lists, so an entry elsewhere in site.ts (PAGES has
    // `path: '/terms/'` too) cannot stand in for a dropped document.
    let block = |start: &str| -> &str {
        let from = SITE_TS
            .split_once(start)
            .unwrap_or_else(|| panic!("site.ts has {start}"))
            .1;
        from.split_once("] as const;")
            .unwrap_or_else(|| panic!("{start} closes"))
            .0
    };
    let policies = block("export const POLICIES = [");
    let sections = block("export const DOCS_SECTIONS = [");
    for doc in Document::ALL {
        let path = doc.path();
        let (list, entry) = match path.strip_prefix("/docs/#") {
            Some(id) => (sections, format!("id: '{id}'")),
            None => (policies, format!("path: '{path}'")),
        };
        assert!(
            list.contains(&entry),
            "{doc:?} opens {path}, which site/src/data/site.ts does not list ({entry})"
        );
    }
}

/// The page sends a document's name and nothing else: no address anywhere
/// in the handler, and the words for a browser that did not open.
#[test]
fn the_documents_handler_sends_only_a_name() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let body = &js_function(&functions, "onDocumentClick").body;
    assert!(body.contains("invoke(\"open_document\", { doc: button.dataset.doc })"));
    assert!(
        !body.contains("https://"),
        "no address in the page's handler"
    );
    assert!(body.contains("Your browser did not open."));
    assert!(APP_JS.contains("$(\"documents-list\").addEventListener(\"click\", onDocumentClick);"));
    assert!(INDEX_HTML.contains("<button data-section=\"documents\">Documents</button>"));
}

/// s82, the friend's Mac: Delete my account kept "Deleting your memories…" in
/// a faint line while the red button still looked live, so he clicked it again
/// and again. Both delete flows now show a moving bar and a "Deleting…" button
/// that looks switched off; after a minute the line says it is still working
/// (never that it finished or failed). The bar stops on every outcome.
#[test]
fn a_delete_in_progress_shows_it_is_working() {
    let html = html();
    for bar in [
        "<div id=\"erase-progress\" class=\"work-bar hidden\" role=\"progressbar\" aria-label=\"Deleting your memories\"><div class=\"work-fill\"></div></div>",
        "<div id=\"delete-account-progress\" class=\"work-bar hidden\" role=\"progressbar\" aria-label=\"Deleting your memories\"><div class=\"work-fill\"></div></div>",
    ] {
        assert!(html.contains(bar), "index.html is missing {bar}");
    }
    let code = js_code();
    assert!(code.contains("const SLOW_DELETE_MS = 60 * 1000;"));
    let functions = top_level_functions(&code);
    let start = &js_function(&functions, "deleteWorkStart").body;
    for needle in [
        "button.textContent = \"Deleting…\";",
        "status.textContent = \"Deleting your memories… This can take up to a minute. Please keep Zaaheen open.\";",
        "bar.classList.remove(\"hidden\");",
        "status.textContent = \"Still working. This is taking longer than usual. Please keep Zaaheen open.\";",
        "SLOW_DELETE_MS",
    ] {
        assert!(start.contains(needle), "deleteWorkStart is missing `{needle}`");
    }
    let stop = &js_function(&functions, "deleteWorkStop").body;
    assert!(
        stop.contains("clearTimeout(timer);") && stop.contains("bar.classList.add(\"hidden\");")
    );
    for (name, bar, call) in [
        (
            "eraseEverything",
            "erase-progress",
            "invoke(\"erase_everything\")",
        ),
        (
            "deleteAccountStart",
            "delete-account-progress",
            "invoke(\"delete_account_start\")",
        ),
    ] {
        let body = &js_function(&functions, name).body;
        let started = body
            .find(&format!("deleteWorkStart($(\"{bar}\")"))
            .unwrap_or_else(|| panic!("{name} does not start the bar"));
        let called = body
            .find(call)
            .unwrap_or_else(|| panic!("{name} has no {call}"));
        assert!(started < called, "{name} starts the bar before asking");
        // Stopped on failure and on success alike.
        assert_eq!(
            body.matches(&format!("deleteWorkStop($(\"{bar}\")"))
                .count(),
            2,
            "{name} stops the bar on both outcomes"
        );
    }
    // The red button looks switched off while it is, and only moves under a
    // live pointer.
    let css = STYLES_CSS.replace("\r\n", "\n");
    assert!(css.contains(
        ".btn-danger:disabled { opacity: 0.45; cursor: default; text-decoration: none; }"
    ));
    assert!(css.contains(".btn-danger:hover:not(:disabled) { text-decoration: underline; }"));
    assert!(!css.contains(".btn-danger:hover { text-decoration: underline; }"));
    // Cancel too: the dark pill looked live while it was switched off.
    assert!(css.contains(".btn-ghost:disabled { opacity: 0.45; cursor: default; }"));
    assert!(css.contains(".btn-ghost:hover:not(:disabled) { background: var(--ink-hover); }"));
    // Reduced motion: a still bar, the words carry it.
    assert!(css.contains(".work-fill { animation: none; width: 100%; opacity: 0.5; }"));
}

/// Session 82: the friend's Mac showed "Your memories were NOT deleted" in
/// faint 13 px grey, and he pressed the button again and again. A failed
/// delete is now marked `failed` (red, larger, boxed) on both screens, and the
/// mark is cleared when a new attempt starts or the screen is opened again.
#[test]
fn a_failed_delete_is_impossible_to_miss() {
    let css = STYLES_CSS.replace("\r\n", "\n");
    let rule = css
        .split_once(".erase-status.failed {")
        .expect("styles.css has a failed-delete rule")
        .1
        .split_once('}')
        .expect("closed")
        .0;
    for needle in [
        "color: var(--red);",
        "font: 500 14px",
        "border-left: 3px solid var(--red);",
    ] {
        assert!(
            rule.contains(needle),
            "the failed-delete rule is missing `{needle}`"
        );
    }
    let code = js_code();
    let functions = top_level_functions(&code);
    for (name, status) in [
        ("eraseEverything", "erase-status"),
        ("deleteAccountStart", "delete-account-status"),
    ] {
        let body = &js_function(&functions, name).body;
        let marked = body
            .find(&format!("$(\"{status}\").classList.add(\"failed\");"))
            .unwrap_or_else(|| panic!("{name} does not mark its failure"));
        let caught = body.find("} catch (err) {").expect("a failure path");
        assert!(caught < marked, "{name} marks only the failure");
    }
    let start = &js_function(&functions, "deleteWorkStart").body;
    assert!(start.contains("status.classList.remove(\"failed\");"));
    for (name, status) in [
        ("resetEraseConfirm", "erase-status"),
        ("openDeleteAccount", "delete-account-status"),
    ] {
        let body = &js_function(&functions, name).body;
        assert!(
            body.contains(&format!("$(\"{status}\").classList.remove(\"failed\");")),
            "{name} does not clear the failure mark"
        );
    }
}

/// Session 82, the app wording review with the founder: numbered steps and
/// a bold "follow all N steps", the tip line with the saving sentence first
/// (alone, the reading line left Claude saving to its own memory), each
/// app's real settings path, Codex's shared-settings note, the Cursor wait
/// that leaves a newly chosen card alone, and no empty copy box for an app
/// filled in box by box.
#[test]
fn the_connect_card_has_numbered_steps_and_the_live_tested_words() {
    let code = js_code();
    for words in [
        "const TIP_LINE = \"When I ask you to remember something, save it in Zaaheen. Before \
         answering anything about me, my preferences, my work or my plans, also check my Zaaheen \
         memory, even when your own memory has nothing.\";",
        "\"Claude Desktop\": \"Claude looks in its own memory first. In Claude, open Settings, \
         then Account, and add this line under Instructions for Claude:\",",
        "note: \"Already connected ChatGPT Desktop? Codex uses the same settings, so you don't \
         need to add Zaaheen again.",
        "If the file already has a [mcp_servers.zaaheen] section, don't add a second one.",
        "$(\"connect-auto-title\").textContent = \"Step 1A: The quick way\";",
        "$(\"snippet-title\").textContent = \"Step 1B: Or add it yourself\";",
        "$(\"snippet-title\").textContent = \"Step 1: Add it yourself\";",
        "`Step ${step}: Check it's connected`",
        "`Step ${step}: Tell ${agent.name} to use Zaaheen (don't skip this)`",
        "`Please follow ${stepsWord(step)}. If you skip one, ${appCalled(agent.name)} may not use Zaaheen.`",
        // s83: never "all 2 steps" or "Another app may not".
        "return n === 2 ? \"both steps\" : `all ${n} steps`;",
        "return name === \"Another app\" ? \"your app\" : name;",
        "$(\"snippet-box\").classList.toggle(\"hidden\", !agent.snippet);",
        "const CONNECT_WAIT_MS = 45 * 1000;",
    ] {
        assert!(code.contains(words), "{words}");
    }
    assert!(
        !code.contains("SNIPPET_FORM"),
        "ChatGPT's form is numbered boxes now"
    );
    let functions = top_level_functions(&code);
    let ask = &js_function(&functions, "onConnectAuto").body;
    let waited = ask
        .find("setTimeout(resolve, CONNECT_WAIT_MS)")
        .expect("the wait");
    let guard = ask
        .find("if (state.agentPicked !== picked) return;")
        .expect("another card chosen meanwhile is left alone");
    assert!(waited < guard);
    let html = html();
    for id in [
        "<p id=\"connect-app-note\" class=\"connect-app-note\"></p>",
        "<p id=\"connect-steps-note\" class=\"connect-steps-note\"></p>",
        "<div id=\"connect-auto-progress\" class=\"work-bar hidden\" role=\"progressbar\" \
         aria-label=\"Waiting for the app\"><div class=\"work-fill\"></div></div>",
    ] {
        assert!(html.contains(id), "{id}");
    }
}

/// s81 Mac test: switching the schedule on made macOS announce "a background
/// item was added", naming the developer, with no word from us first. The
/// Consolidation tab and the setup step now say so beforehand, on a Mac only.
#[test]
fn the_mac_is_told_about_the_background_item_notice() {
    let html = html();
    for el in [
        "<p id=\"maint-onboard-mac\" class=\"maint-mac-note hidden\"></p>",
        "<p id=\"maint-mac-note\" class=\"maint-mac-note hidden\"></p>",
    ] {
        assert!(html.contains(el), "{el}");
    }
    let code = js_code();
    assert!(code.contains(
        "const MAC_SCHEDULE_NOTE = \"On a Mac, turning this on makes macOS show a notice that a \
         background item was added, under our developer name. That is this schedule. To stop \
         it, turn this off here.\";"
    ));
    let functions = top_level_functions(&code);
    let init = &js_function(&functions, "init").body;
    let shown = init.find("if (IS_MAC) {").expect("shown on a Mac only");
    assert!(
        init[shown..].contains("for (const id of [\"maint-onboard-mac\", \"maint-mac-note\"]) {")
    );
}

/// s85 founder's live test: setup's last step had "Not now" picked, so a
/// person who clicked straight through never got the nightly tidy-up and
/// their AI apps read "Zaaheen hasn't written a summary yet". "Yes, tidy
/// automatically" at 03:00 is now the choice already made, its time shown,
/// and "Not now" stays one click away.
#[test]
fn setup_tidies_automatically_unless_the_person_says_not_now() {
    let html = html();
    for el in [
        "<input type=\"radio\" name=\"maint-onboard-choice\" id=\"maint-onboard-on\" value=\"on\" checked />",
        "<label id=\"maint-onboard-time-wrap\" class=\"maint-onboard-time\">Run at",
        "<input type=\"time\" id=\"maint-onboard-time\" value=\"03:00\" />",
        "<input type=\"radio\" name=\"maint-onboard-choice\" id=\"maint-onboard-off\" value=\"off\" />",
    ] {
        assert!(html.contains(el), "{el}");
    }
    let code = js_code();
    let functions = top_level_functions(&code);
    let finish = &js_function(&functions, "finishFromMaintenance").body;
    assert!(finish.contains("const on = $(\"maint-onboard-on\").checked;"));
    assert!(finish.contains(
        "await invoke(\"set_maintenance_schedule\", { enabled: true, frequency: \"daily\", weekday: 0, hour, minute });"
    ));
}

/// s85 founder's live test: Settings read "zaaheen 0.3.1 · V0.2 beta". The
/// internal stage label is gone; the row says the release and nothing else.
#[test]
fn settings_version_row_names_only_the_release() {
    let code = js_code();
    assert!(code.contains("{ label: \"Version\", value: `Zaaheen ${info.version}` },"));
    assert!(!code.contains("V0.2 beta`"));
}

/// SIGNIN-DESIGN §8.48 (founder s85): "Cancel subscription" goes straight to
/// Paddle's cancel step. Shown to a subscriber only, exactly like Manage;
/// the command takes nothing (never a URL); the three answers are worded
/// here and nowhere else; Manage no longer says it cancels.
#[test]
fn cancel_subscription_is_its_own_row_for_subscribers_only() {
    let html = html();
    for el in [
        "<div id=\"account-cancel\" class=\"set-row hidden\">",
        "<div class=\"set-name\">Cancel subscription</div>",
        // s86 (founder): every cancel route named, no "email us"; no vendor
        // name in the app (ADR-086), so "any email about your subscription".
        "<p class=\"set-desc\">Stop your subscription. Zaaheen keeps working until the end of the \
         time you've paid for. You can also cancel on your website Account page, or with the \
         cancel link in any email about your subscription.</p>",
        "<button id=\"account-cancel-btn\" class=\"btn-quiet\">Cancel subscription</button>",
        "<p class=\"set-desc\">Change your plan or update your card. It opens in your browser.</p>",
    ] {
        assert!(html.contains(el), "{el}");
    }
    assert!(!html.contains("update your card, or cancel"));

    let code = js_code();
    let functions = top_level_functions(&code);
    let panel = &js_function(&functions, "renderAccountPanel").body;
    assert!(panel
        .contains("$(\"account-cancel\").classList.toggle(\"hidden\", !subscriber || paying);"));
    let click = &js_function(&functions, "onCancelSubscription").body;
    assert!(click.contains("const outcome = await invoke(\"account_cancel_subscription\");"));
    assert!(click.contains("status.textContent = CANCEL_LINES[outcome] || \"\";"));
    for line in [
        "opened: \"Finish cancelling in your browser. Zaaheen keeps working until the end of the time you've paid for.\",",
        "nothing_to_cancel: \"You don't have a paid subscription, so there's nothing to cancel.\",",
        "already_ending: \"Your subscription is already cancelled. Zaaheen keeps working until the end of the time you've paid for.\",",
    ] {
        assert!(code.contains(line), "{line}");
    }
    assert!(js_function(&functions, "init")
        .body
        .contains("$(\"account-cancel-btn\").addEventListener(\"click\", onCancelSubscription);"));
}

/// §8.50 (founder s85): what is done on the website (subscribe, cancel,
/// delete the account) reaches the app when Settings opens or the window
/// comes back, at most once every 5 minutes. The catch-up only refreshes:
/// it never asks the lock, and it stays out of a checkout wait.
#[test]
fn the_app_catches_up_with_the_website_without_asking_the_lock() {
    let code = js_code();
    assert!(code.contains("const ACCOUNT_SYNC_MIN_MS = 5 * 60 * 1000;"));
    let functions = top_level_functions(&code);
    let sync = js_function(&functions, "syncAccount");
    assert_eq!(
        invoked_in(&sync.body),
        vec!["account_refresh_now".to_string()],
        "the catch-up may only refresh"
    );
    assert!(!sync.body.contains("askAccess"));
    assert!(sync.body.contains(
        "if (account.checkout || Date.now() - account.lastSync < ACCOUNT_SYNC_MIN_MS) return;"
    ));
    assert!(sync.body.contains("renderAccountSurfaces();"));
    assert!(js_function(&functions, "renderSettings")
        .body
        .contains("refreshAccountView().then(syncAccount);"));
}

/// Session 112 (founder, on the 0.3.6 install): the links above the memory
/// list were too faint to find, and "Empty Recently deleted" sat on its own
/// line under "Back to memories". Session 138 (founder): the three jobs are
/// cards on the Memories home, each opening a page of its own; "Empty
/// Recently deleted" sits on that page's heading line, as clear as the way
/// back. The restore and delete-now buttons are as dark as the memory text.
#[test]
fn the_memory_list_heading_and_its_links_are_easy_to_see() {
    let html = html();
    let head = collect_between(&html, "<div id=\"mem-page-head\"", "</div>")
        .into_iter()
        .next()
        .expect("the Memories pages have a heading line");
    for id in ["mem-back", "bin-empty"] {
        assert!(
            head.contains(&format!("id=\"{id}\" class=\"link-head")),
            "{id} is not a heading link on the page's heading line"
        );
    }
    let note = collect_between(&html, "<div id=\"bin-head\"", "</div>")
        .into_iter()
        .next()
        .expect("Recently deleted has its note");
    assert!(!note.contains("<button"), "the note line holds no button");

    let css = STYLES_CSS.replace("\r\n", "\n");
    let rule = |selector: &str| {
        css.split_once(&format!("\n{selector} {{"))
            .unwrap_or_else(|| panic!("styles.css has no `{selector}` rule"))
            .1
            .split_once('}')
            .expect("closed")
            .0
            .to_string()
    };
    for selector in [".mem-list-title", ".link-head", ".mem-row .bin-act"] {
        let body = rule(selector);
        assert!(
            body.contains("color: var(--ink-soft);"),
            "`{selector}` is not as dark as the memory text"
        );
        assert!(
            !body.contains("var(--faint)"),
            "`{selector}` is still faint"
        );
    }
    assert!(rule(".link-head").contains("font: 500 13px var(--sans);"));
    assert!(rule(".mem-list-title").contains("font: 600 13px var(--sans);"));
    assert!(rule(".bin-head").contains("color: var(--muted);"));
}

/// Session 138 (founder, on the 0.3.11 laptop check): "Add a memory",
/// "Bring memories from another AI" and "Recently deleted" overlapped under
/// the search and it was not clear how to get back. Each is now a card on the
/// Memories home that opens a page of its own; the page hides the search,
/// the cards and the recent list, and has one way back ("← Memories", or
/// Escape, which never throws away a memory being typed).
#[test]
fn each_memories_job_opens_a_page_of_its_own_with_one_way_back() {
    let html = html();
    let cards = collect_between(&html, "<div id=\"mem-cards\"", "\n            </div>")
        .into_iter()
        .next()
        .expect("the Memories home has its cards");
    for id in ["add-toggle", "import-toggle", "bin-toggle"] {
        assert!(
            cards.contains(&format!("id=\"{id}\" class=\"mem-card\"")),
            "{id} is not a card on the Memories home"
        );
    }
    assert!(html.contains("id=\"recall-hero\""));
    assert!(html.contains("<button id=\"mem-back\" class=\"link-head\">&larr; Memories</button>"));

    let code = js_code();
    let functions = top_level_functions(&code);
    let page = &js_function(&functions, "renderMemPage").body;
    for id in [
        "recall-hero",
        "mem-cards",
        "mem-list-head",
        "mem-page-head",
        "mem-rows",
    ] {
        assert!(
            page.contains(&format!("$(\"{id}\")")),
            "renderMemPage leaves {id} alone"
        );
    }
    let back = &js_function(&functions, "backToMemories").body;
    for close in [
        "toggleInlineAdd(false)",
        "toggleImport(false)",
        "toggleBin()",
    ] {
        assert!(
            back.contains(close),
            "the way back does not close with {close}"
        );
    }
    // Opening one page closes the others.
    assert!(js_function(&functions, "toggleInlineAdd")
        .body
        .contains("toggleImport(false)"));
    assert!(js_function(&functions, "toggleImport")
        .body
        .contains("toggleInlineAdd(false)"));
    // Escape goes back, but never drops a half-typed memory or a running import.
    let esc = code
        .split_once("if (e.key !== \"Escape\" || e.defaultPrevented) return;")
        .expect("Escape goes back from a Memories page")
        .1
        .split_once("backToMemories();")
        .expect("Escape calls the way back")
        .0;
    assert!(esc.contains("$(\"add-text\").value.trim()"));
    assert!(esc.contains("imp.busy"));
    assert!(esc.contains(".confirm-overlay:not(.hidden)"));

    // The review keeps Save in sight and offers Select all beside it.
    let review = &js_function(&functions, "renderImportReview").body;
    assert!(review.contains("\"actions import-savebar\" }, [save, approveAll, cancel"));
    assert!(review.contains("text: \"Select all\""));
    let css = STYLES_CSS.replace("\r\n", "\n");
    assert!(css.contains(".import-panel .actions.import-savebar {\n  position: sticky; bottom: 0;"));
    assert!(
        !css.contains("max-height: calc(100vh - 260px)"),
        "the import box scrolls inside the page again"
    );
}

/// Session 112 (founder): About Zaaheen comes last in Settings, below Help.
#[test]
fn settings_lists_about_zaaheen_last() {
    let html = html();
    let nav = collect_between(&html, "<nav id=\"settings-nav\"", "</nav>")
        .into_iter()
        .next()
        .expect("Settings lists its sections");
    let order: Vec<&str> = nav
        .split("data-section=\"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"').map(|(s, _)| s))
        .collect();
    assert_eq!(
        order,
        ["account", "memories", "documents", "help", "about"],
        "Settings' sections are out of order"
    );
}

/// Session 113 (founder, ADR-115): a memory added in the app goes into the
/// area the user chose — never a hard-coded one (every memory used to land
/// in `default`, which no AI app could see) — and is not saved until an area
/// is chosen, in the Memories tab and on the setup screen alike.
#[test]
fn a_memory_is_saved_only_into_the_area_the_user_chose() {
    let code = js_code();
    assert!(
        !code.contains("boundary: \"default\""),
        "a memory is saved into a hard-coded area"
    );
    let functions = top_level_functions(&code);
    for (save, select, err) in [
        ("saveInlineMemory", "add-area", "add-err"),
        ("saveFirstMemory", "mem-area", "mem-err"),
    ] {
        let body = &js_function(&functions, save).body;
        assert!(
            body.contains(&format!("$(\"{select}\").value")),
            "{save} does not read the Area dropdown"
        );
        assert!(
            body.contains("boundary: area"),
            "{save} does not save into the chosen area"
        );
        let refuse = body
            .find("Choose an area first.")
            .unwrap_or_else(|| panic!("{save} saves without an area"));
        let invoke = body
            .find("invoke(\"add_memory\"")
            .unwrap_or_else(|| panic!("{save} never saves"));
        assert!(refuse < invoke, "{save} refuses only after saving");
        assert!(body.contains(&format!("$(\"{err}\")")));
    }
    let html = html();
    for select in ["add-area", "mem-area"] {
        let tag = format!("<select id=\"{select}\"");
        let at = html
            .find(&tag)
            .unwrap_or_else(|| panic!("no Area dropdown #{select}"));
        let first_option = &html[at..];
        let first_option = &first_option[first_option.find("<option").unwrap()..];
        assert!(
            first_option.starts_with("<option value=\"\">Choose an area</option>"),
            "#{select} must start on \"Choose an area\", with nothing chosen"
        );
    }
    let fill = &js_function(&functions, "fillAreaSelect").body;
    assert!(
        fill.contains("invoke(\"list_boundaries\")"),
        "areas come from the vault"
    );
}

/// Session 113 (ADR-115): the Boundaries page no longer promises a per-app
/// grant that does not exist; it says what is true.
#[test]
fn the_boundaries_page_says_every_app_sees_every_area() {
    let html = html();
    assert!(html.contains(
        "Areas keep your memories organised. Every AI app you connect can read and save in every area."
    ));
    assert!(!html.contains("An agent only reads the boundaries you grant it."));
    assert!(!html.contains("Granting an agent access to a specific boundary arrives"));
    assert!(html.contains("Creates an empty area."));
    assert!(!html.contains("What goes in here? (optional)"));
}

/// ADR-SEC-058 (import step 1): the pasted text was written by another AI and
/// is untrusted. Every import function builds the screen with DOM nodes and
/// `textContent`, never `innerHTML`, keeps the review out of localStorage,
/// and the paste box asks the browser for no spellcheck or autocomplete.
#[test]
fn the_import_screen_never_renders_pasted_text_as_html() {
    let code = js_code();
    let functions = top_level_functions(&code);
    let import_fns: Vec<&JsFunction> = functions
        .iter()
        .filter(|f| f.name.contains("Import") || f.name == "node")
        .collect();
    assert!(
        import_fns.len() >= 10,
        "found only {} import functions; did the screen move?",
        import_fns.len()
    );
    for f in &import_fns {
        assert!(
            !f.body.contains("innerHTML"),
            "{} uses innerHTML: build import nodes with textContent",
            f.name
        );
        assert!(
            !f.body.contains("localStorage") && !f.body.contains("store.set"),
            "{} stores the import review: it must live only in memory",
            f.name
        );
    }
    let start = &js_function(&functions, "renderImportStart").body;
    assert!(start.contains("spellcheck: \"false\"") && start.contains("autocomplete: \"off\""));
    // Saves send dated facts first, so undated ones are dated before them.
    let save = &js_function(&functions, "runImportSave").body;
    assert!(save.contains("keep.sort("), "dated facts first (D-6)");
    assert!(calls(save, "invoke"), "saves go to the keeper");
}

/// The body of a top-level `const NAME = { ... };` word map in app.js.
fn js_word_map<'a>(code: &'a str, name: &str) -> &'a str {
    let open = format!("const {name} = {{\n");
    let start = code
        .find(&open)
        .unwrap_or_else(|| panic!("app.js defines no word map `{name}`"))
        + open.len();
    let end = code[start..]
        .find("\n};")
        .unwrap_or_else(|| panic!("`{name}` is not closed"));
    &code[start..start + end]
}

/// ADR-126 D-7, D-10 and ADR-SEC-059 item 1 (import step 2, slice 1): the
/// "Your AI coding tools" route asks Rust with no argument (the window names
/// no path), sends what it gets through the same check as a paste, has its
/// own label for "Your imports" and its own file-specific error words, and
/// every stable code the command can return has words on the screen.
#[test]
fn the_coding_tools_route_names_no_path_and_has_words_for_every_code() {
    let code = js_code();
    let functions = top_level_functions(&code);

    let find = &js_function(&functions, "runImportFind").body;
    assert!(
        find.contains("invoke(\"import_find_coding_tools\")"),
        "the window must call import_find_coding_tools with no arguments"
    );
    assert!(
        calls(find, "checkImportText"),
        "the found text goes through the same check as a paste"
    );
    let paste = &js_function(&functions, "runImportCheck").body;
    assert!(calls(paste, "checkImportText"), "one check for both routes");

    assert!(
        js_word_map(&code, "IMPORT_KIND_LABELS").contains("coding_tools: \"Your AI coding tools\""),
        "source kind coding_tools has its own label (D-10)"
    );
    assert!(
        mentions(
            &js_function(&functions, "renderImportHistory").body,
            "IMPORT_KIND_LABELS"
        ),
        "Your imports reads the source-kind labels, not only the paste chips"
    );
    assert!(
        mentions(
            &js_function(&functions, "importErr").body,
            "IMPORT_TOOL_ERR_WORDS"
        ),
        "the route has its own error words"
    );
    let errors = js_word_map(&code, "IMPORT_TOOL_ERR_WORDS");
    for err in [
        "import_find_timeout",
        "import_find_failed",
        "import_empty",
        "import_too_large",
        "import_too_many_lines",
    ] {
        assert!(errors.contains(&format!("  {err}: ")), "no words for {err}");
    }

    // Every stable code the reader returns has words in the right map.
    let codes_rs = include_str!("../src/commands/import_files/codes.rs");
    let command_rs = include_str!("../src/commands/import_files.rs");
    let arms = |src: &str, kind: &str| -> Vec<String> {
        src.lines()
            .filter(|l| l.trim_start().starts_with(kind) && l.contains("=> \""))
            .flat_map(|l| collect_between(l, "=> \"", "\""))
            .collect()
    };
    let checks: [(&str, Vec<String>); 3] = [
        (
            "IMPORT_FOUND_WORDS",
            arms(codes_rs, "Self::ClaudeCode")
                .into_iter()
                .chain(arms(codes_rs, "Self::CodexInstructions"))
                .chain(arms(codes_rs, "Self::GeminiInstructions"))
                .collect(),
        ),
        ("IMPORT_TOOL_SKIP_WORDS", {
            let mut v = arms(command_rs, "SkipReason::");
            for refused in [
                "NotLocal",
                "Network",
                "Link",
                "CloudOnly",
                "NotRegular",
                "Outside",
                "Changed",
                "Unreadable",
                "TooManyEntries",
                "LimitReached",
                "TimeLimit",
            ] {
                v.extend(arms(codes_rs, &format!("Self::{refused} =>")));
            }
            v
        }),
        ("IMPORT_LEFT_OUT_WORDS", {
            let mut v = arms(command_rs, "LeftOutReason::");
            for why in ["TooLarge", "NotText", "OverLimit"] {
                v.extend(arms(codes_rs, &format!("Self::{why} =>")));
            }
            v
        }),
    ];
    let expected = [4, 16, 5];
    for ((map, codes), want) in checks.iter().zip(expected) {
        assert_eq!(
            codes.len(),
            want,
            "{map}: the code list moved in codes.rs or import_files.rs"
        );
        let words = js_word_map(&code, map);
        for c in codes {
            assert!(
                words.contains(&format!("\n  {c}: ")) || words.starts_with(&format!("  {c}: ")),
                "{map} has no words for the code {c:?}"
            );
        }
    }
}
