//! The coding-tools reader on a fake home in a temp folder (ADR-SEC-059
//! tests, IMPORT-STEP2-DESIGN §4). Never the real home.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;

use std::sync::Arc;

use super::checks::encode_path;
use super::reader::{collect, Collected, LeftOutWhy, Limits, Places, Refused, Tool};
use super::{find, start_read, FindResult, ReaderSlot, ERR_BUSY};

const FEEDBACK: &str = "---\ntype: feedback\n---\nWrite failing tests first.\n";
const USER: &str = "---\ntype: user\n---\nThe user lives in Porto.\n";
/// Text that must never reach the import: it sits in files the reader has
/// no business opening.
const SENTINEL: &str = "SENTINEL-must-not-be-read";

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn fake_home() -> (TempDir, Places) {
    let dir = tempfile::tempdir().unwrap();
    let places = Places {
        home: dir.path().to_path_buf(),
        claude_config_dir: None,
    };
    (dir, places)
}

fn memory_dir(home: &Path, project: &str) -> PathBuf {
    home.join(".claude")
        .join("projects")
        .join(project)
        .join("memory")
}

fn names(c: &Collected) -> Vec<String> {
    let mut n: Vec<String> = c.files.iter().map(|f| f.name.clone()).collect();
    n.sort();
    n
}

fn refused(c: &Collected, reason: Refused) -> usize {
    c.refused.get(&reason).copied().unwrap_or(0)
}

fn left_out(c: &Collected) -> Vec<(String, LeftOutWhy)> {
    c.left_out.clone()
}

#[test]
fn only_the_fixed_files_are_read() {
    let (_dir, places) = fake_home();
    let home = &places.home;
    write(
        &home.join(".claude/CLAUDE.md"),
        b"Answer in plain English.\n",
    );
    write(&home.join(".codex/AGENTS.md"), b"Prefer small commits.\n");
    write(&home.join(".gemini/GEMINI.md"), b"Use metric units.\n");
    let memory = memory_dir(home, "C--Projects-App");
    write(&memory.join("feedback_tests.md"), FEEDBACK.as_bytes());
    write(&memory.join("user_home.md"), USER.as_bytes());
    write(&memory.join("MEMORY.md"), SENTINEL.as_bytes());
    // Beside every fixed path: secrets and unrelated notes.
    for beside in [
        home.join(".env"),
        home.join("notes.md"),
        home.join(".claude/.env"),
        home.join(".claude/notes.md"),
        home.join(".claude/settings.json"),
        home.join(".codex/notes.md"),
        home.join(".codex/auth.json"),
        home.join(".gemini/.env"),
        memory.join(".env"),
        memory.join("notes.txt"),
        home.join(".claude/projects/C--Projects-App/notes.md"),
        home.join(".claude/projects/C--Projects-App/memory/sub/deep.md"),
        home.join(".claude/projects/stray.md"),
    ] {
        write(&beside, SENTINEL.as_bytes());
    }

    let c = collect(&places, &Limits::default());
    assert_eq!(
        names(&c),
        vec![
            "AGENTS.md",
            "CLAUDE.md",
            "GEMINI.md",
            "Projects-App/feedback_tests.md",
            "Projects-App/user_home.md",
        ]
    );
    assert!(c.files.iter().all(|f| !f.text.contains(SENTINEL)));
    assert_eq!(c.found.get(&Tool::ClaudeCodeNotes), Some(&2));
    assert_eq!(c.projects, 1);
    assert!(c.left_out.is_empty());

    let result = find(&places, &Limits::default());
    assert!(!result.text.contains(SENTINEL));
    assert!(result.text.contains("Answer in plain English."));
    assert!(result.text.contains("Write failing tests first."));
    assert!(result.text.contains("The user lives in Porto."));
    let tools: Vec<&str> = result.found.iter().map(|f| f.tool).collect();
    assert_eq!(
        tools,
        vec![
            "claude_code_notes",
            "claude_code_instructions",
            "codex_instructions",
            "gemini_instructions"
        ]
    );
    assert_eq!(result.found[0].projects, Some(1));
    assert_eq!(result.found[1].projects, None);
}

#[test]
fn nothing_there_finds_nothing() {
    let (_dir, places) = fake_home();
    assert_eq!(find(&places, &Limits::default()), FindResult::default());
}

#[test]
fn claude_config_dir_is_honoured() {
    let (_dir, mut places) = fake_home();
    let home = places.home.clone();
    write(&home.join(".claude/CLAUDE.md"), SENTINEL.as_bytes());
    write(
        &memory_dir(&home, "C--old").join("feedback_a.md"),
        SENTINEL.as_bytes(),
    );
    let custom = home.join("custom-claude");
    write(&custom.join("CLAUDE.md"), b"Be brief.\n");
    write(
        &custom.join("projects/-Users-me-app/memory/feedback_a.md"),
        FEEDBACK.as_bytes(),
    );
    // Not writable by others, whatever the runner's umask.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&custom, fs::Permissions::from_mode(0o755)).unwrap();
    }
    places.claude_config_dir = Some(custom);

    let c = collect(&places, &Limits::default());
    assert_eq!(names(&c), vec!["CLAUDE.md", "me-app/feedback_a.md"]);
    assert!(c.files.iter().all(|f| !f.text.contains(SENTINEL)));
}

#[test]
fn a_relative_claude_config_dir_is_refused() {
    let (_dir, mut places) = fake_home();
    places.claude_config_dir = Some(PathBuf::from("relative/claude"));
    let c = collect(&places, &Limits::default());
    assert_eq!(refused(&c, Refused::NotLocal), 1);
    assert!(c.files.is_empty());
}

#[test]
fn oversize_nul_and_invalid_utf8_are_left_out_and_named() {
    let (_dir, places) = fake_home();
    let memory = memory_dir(&places.home, "p");
    let limits = Limits {
        file_bytes: 64,
        ..Limits::default()
    };
    write(&memory.join("feedback_big.md"), &[b'a'; 65]);
    write(&memory.join("feedback_edge.md"), FEEDBACK.as_bytes()); // 50 bytes
    write(
        &memory.join("feedback_nul.md"),
        b"---\ntype: user\n---\na\0b\n",
    );
    write(
        &memory.join("feedback_bad.md"),
        b"---\ntype: user\n---\n\xC3\x28\n",
    );

    let c = collect(&places, &limits);
    assert_eq!(names(&c), vec!["p/feedback_edge.md"]);
    let mut out = left_out(&c);
    out.sort_by_key(|(name, _)| name.clone());
    assert_eq!(
        out,
        vec![
            ("p/feedback_bad.md".to_string(), LeftOutWhy::NotText),
            ("p/feedback_big.md".to_string(), LeftOutWhy::TooLarge),
            ("p/feedback_nul.md".to_string(), LeftOutWhy::NotText),
        ]
    );

    let result = find(&places, &limits);
    let codes: Vec<&str> = result.left_out.iter().map(|l| l.reason).collect();
    // Walk order: names sorted (bad, big, nul).
    assert_eq!(codes, vec!["not_text", "too_large", "not_text"]);
}

#[test]
fn a_utf16_file_is_read() {
    let (_dir, places) = fake_home();
    let utf16: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(
            "Answer in plain English.\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    write(&places.home.join(".claude/CLAUDE.md"), &utf16);
    let result = find(&places, &Limits::default());
    assert!(result.text.contains("Answer in plain English."));
}

#[test]
fn the_caps_hold() {
    let (_dir, places) = fake_home();
    for p in 0..4 {
        let memory = memory_dir(&places.home, &format!("proj{p}"));
        for n in 0..3 {
            write(
                &memory.join(format!("feedback_{n}.md")),
                FEEDBACK.as_bytes(),
            );
        }
    }
    // Projects: 3 of 4 looked into.
    let limits = Limits {
        projects: 3,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert_eq!(c.projects, 3);
    assert_eq!(c.files.len(), 9);
    assert_eq!(refused(&c, Refused::LimitReached), 1);

    // Notes per project: 2 of 3.
    let limits = Limits {
        notes_per_project: 2,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert_eq!(c.files.len(), 8);
    assert_eq!(refused(&c, Refused::LimitReached), 4);

    // Notes in all: 5.
    let limits = Limits {
        notes: 5,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert_eq!(c.files.len(), 5);
    assert_eq!(refused(&c, Refused::LimitReached), 7);

    // Entries listed per folder: 2 of the 4 projects, 2 of each 3 notes.
    let limits = Limits {
        entries_per_dir: 2,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert_eq!(c.files.len(), 4);
    assert_eq!(refused(&c, Refused::TooManyEntries), 3);
    // The first names in order, whatever order the disk lists them in.
    assert_eq!(
        names(&c),
        vec![
            "proj0/feedback_0.md",
            "proj0/feedback_1.md",
            "proj1/feedback_0.md",
            "proj1/feedback_1.md",
        ]
    );

    // Bytes in all: room for two notes (50 bytes each).
    let limits = Limits {
        total_bytes: 100,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert_eq!(c.files.len(), 2);
    assert_eq!(c.left_out.len(), 10);
    assert!(c.left_out.iter().all(|(_, w)| *w == LeftOutWhy::OverLimit));
}

#[test]
fn the_time_budget_stops_the_read() {
    let (_dir, places) = fake_home();
    write(&places.home.join(".claude/CLAUDE.md"), b"Be brief.\n");
    write(
        &memory_dir(&places.home, "p").join("feedback_a.md"),
        FEEDBACK.as_bytes(),
    );
    let limits = Limits {
        budget: Duration::ZERO,
        ..Limits::default()
    };
    let c = collect(&places, &limits);
    assert!(c.files.is_empty());
    assert_eq!(refused(&c, Refused::TimeLimit), 1);
}

#[test]
fn left_out_names_are_relative_and_cleaned() {
    let (_dir, places) = fake_home();
    // A folder named the way Claude Code names one under the home folder.
    let folder = format!("{}-code-app", encode_path(&places.home.to_string_lossy()));
    let memory = memory_dir(&places.home, &folder);
    let long = format!("feedback_{}\u{200B}.md", "x".repeat(100));
    write(&memory.join(&long), b"\0");
    let result = find(&places, &Limits::default());
    assert_eq!(result.left_out.len(), 1);
    let name = &result.left_out[0].name;
    assert!(name.starts_with("code-app/feedback_x"), "{name}");
    assert!(!name.contains('\u{200B}'));
    assert!(name.chars().count() <= 80);
    let home = places.home.to_string_lossy().into_owned();
    assert!(!name.contains(&home));
    // Not even the home folder's own name (on a real computer, the account).
    let account = places
        .home
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let account = encode_path(&account);
    assert!(!name.contains(account.trim_matches('-')));
}

#[test]
fn notes_kept_for_the_home_folder_itself_are_named_home() {
    let (_dir, places) = fake_home();
    let folder = encode_path(&places.home.to_string_lossy());
    write(
        &memory_dir(&places.home, &folder).join("feedback_a.md"),
        FEEDBACK.as_bytes(),
    );
    let c = collect(&places, &Limits::default());
    assert_eq!(names(&c), vec!["home/feedback_a.md"]);
}

#[tokio::test]
async fn a_second_read_while_one_runs_is_busy() {
    let (_dir, places) = fake_home();
    let slot = ReaderSlot::new();
    // Stand in for a read in progress: hold the one permit.
    let held = Arc::clone(&slot.0).try_acquire_owned().unwrap();
    assert_eq!(
        start_read(&slot, places.clone(), Limits::default()).err(),
        Some(ERR_BUSY)
    );
    drop(held);
    let first = start_read(&slot, places.clone(), Limits::default()).unwrap();
    assert_eq!(first.await.unwrap(), FindResult::default());
    // The thread has ended, so its permit is back.
    let again = start_read(&slot, places, Limits::default()).unwrap();
    assert_eq!(again.await.unwrap(), FindResult::default());
    assert_eq!(slot.0.available_permits(), 1);
}

#[test]
fn an_unsafe_claude_config_dir_is_refused() {
    let (_dir, mut places) = fake_home();
    write(&places.home.join("CLAUDE.md"), b"Be brief.\n");
    // The home folder itself.
    places.claude_config_dir = Some(places.home.clone());
    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty(), "read {:?}", names(&c));
    assert_eq!(refused(&c, Refused::UnsafeFolder), 1);
    // A drive's (or the file system's) top level.
    let top = places.home.ancestors().last().unwrap().to_path_buf();
    places.claude_config_dir = Some(top);
    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty(), "read {:?}", names(&c));
    assert_eq!(refused(&c, Refused::UnsafeFolder), 1);
}

mod os;
