//! The coding-tools reader on a fake home in a temp folder (ADR-SEC-059
//! tests, IMPORT-STEP2-DESIGN §4). Never the real home.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;

use super::reader::{collect, Collected, LeftOutWhy, Limits, Places, Refused, Tool};
use super::{find, FindResult};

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
    places.claude_config_dir = Some(custom);

    let c = collect(&places, &Limits::default());
    assert_eq!(names(&c), vec!["CLAUDE.md", "Users-me-app/feedback_a.md"]);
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
    out.sort_by(|a, b| a.0.cmp(&b.0));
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

/// Make a file link; `false` where this computer does not allow it (a
/// Windows account without the symlink privilege or Developer Mode).
fn try_symlink_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

fn try_symlink_dir(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.is_ok()
}

#[test]
fn links_are_refused() {
    let (_dir, places) = fake_home();
    let home = places.home.clone();
    let outside = home.join("elsewhere");
    write(&outside.join("secret.md"), FEEDBACK.as_bytes());
    write(&outside.join("memory/feedback_x.md"), FEEDBACK.as_bytes());
    fs::create_dir_all(home.join(".claude")).unwrap();
    let memory = memory_dir(&home, "p");
    fs::create_dir_all(&memory).unwrap();

    if !try_symlink_file(&outside.join("secret.md"), &home.join(".claude/CLAUDE.md")) {
        eprintln!("skipped: this account cannot create links");
        return;
    }
    assert!(try_symlink_file(
        &outside.join("secret.md"),
        &memory.join("feedback_link.md")
    ));
    assert!(try_symlink_dir(
        &outside,
        &home.join(".claude/projects/linked")
    ));

    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty(), "read {:?}", names(&c));
    assert_eq!(refused(&c, Refused::Link), 3);
}

#[cfg(unix)]
#[test]
fn the_safe_open_refuses_a_link_itself() {
    let (_dir, places) = fake_home();
    let target = places.home.join("t.md");
    write(&target, b"x");
    let link = places.home.join("l.md");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(super::safe::open_no_follow(&target).is_ok());
    assert!(
        super::safe::open_no_follow(&link).is_err(),
        "O_NOFOLLOW must refuse a final link"
    );
}

#[cfg(windows)]
#[test]
fn a_junction_is_refused() {
    let (_dir, places) = fake_home();
    let home = places.home.clone();
    let outside = home.join("elsewhere");
    write(&outside.join("memory/feedback_x.md"), FEEDBACK.as_bytes());
    write(&outside.join("feedback_y.md"), FEEDBACK.as_bytes());
    let projects = home.join(".claude/projects");
    fs::create_dir_all(projects.join("real")).unwrap();
    let junction = |link: &Path, target: &Path| {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    // A project folder that is a junction, and a notes folder that is one.
    assert!(junction(&projects.join("joined"), &outside));
    assert!(junction(&projects.join("real/memory"), &outside));

    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty(), "read {:?}", names(&c));
    assert_eq!(refused(&c, Refused::Link), 2);
}

#[cfg(windows)]
#[test]
fn the_safe_open_does_not_follow_a_link() {
    use std::os::windows::fs::symlink_file;
    let (_dir, places) = fake_home();
    let target = places.home.join("t.md");
    write(&target, b"x");
    let link = places.home.join("l.md");
    if symlink_file(&target, &link).is_err() {
        eprintln!("skipped: this account cannot create links");
        return;
    }
    // FILE_FLAG_OPEN_REPARSE_POINT opens the link itself, which the
    // handle check then refuses.
    let file = super::safe::open_no_follow(&link).unwrap();
    assert!(file.metadata().unwrap().file_type().is_symlink());
}

#[cfg(unix)]
#[test]
fn a_fifo_does_not_hang() {
    use std::sync::mpsc;
    let (_dir, places) = fake_home();
    let memory = memory_dir(&places.home, "p");
    fs::create_dir_all(&memory).unwrap();
    fs::create_dir_all(places.home.join(".claude")).unwrap();
    let fifos = [
        memory.join("feedback_pipe.md"),
        places.home.join(".claude/CLAUDE.md"),
    ];
    for fifo in &fifos {
        let made = std::process::Command::new("mkfifo")
            .arg(fifo)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !made {
            eprintln!("skipped: mkfifo is not available");
            return;
        }
    }
    let (tx, rx) = mpsc::channel();
    let fifo = fifos[0].clone();
    std::thread::spawn(move || {
        let c = collect(&places, &Limits::default());
        // Even a direct open of the FIFO returns at once (O_NONBLOCK).
        let opened = super::safe::open_no_follow(&fifo).is_ok();
        let _ = tx.send((c.files.len(), refused(&c, Refused::NotRegular), opened));
    });
    let (read, not_regular, opened) = rx
        .recv_timeout(Duration::from_secs(4))
        .expect("the reader hung on a FIFO");
    assert_eq!(read, 0);
    assert_eq!(not_regular, 2);
    assert!(opened);
}

#[test]
fn left_out_names_are_relative_and_cleaned() {
    let (_dir, places) = fake_home();
    let memory = memory_dir(&places.home, "C--Projects-App");
    let long = format!("feedback_{}\u{200B}.md", "x".repeat(100));
    write(&memory.join(&long), b"\0");
    let result = find(&places, &Limits::default());
    assert_eq!(result.left_out.len(), 1);
    let name = &result.left_out[0].name;
    assert!(name.starts_with("Projects-App/feedback_x"));
    assert!(!name.contains('\u{200B}'));
    assert!(name.chars().count() <= 80);
    let home = places.home.to_string_lossy().into_owned();
    assert!(!name.contains(&home));
}
