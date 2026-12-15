//! The reader against what each OS can put in its way: links, junctions,
//! FIFOs, hard links, files swapped after the check, folders others can
//! write. Skipped where the OS cannot make the case.

use std::fs;
use std::path::Path;

use super::super::reader::{collect, Limits, Refused};
use super::{fake_home, memory_dir, names, refused, write, FEEDBACK};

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
    assert!(super::super::safe::open_no_follow(&target).is_ok());
    assert!(
        super::super::safe::open_no_follow(&link).is_err(),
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
    // `mklink` reads a `/` inside a path as a switch, so hand it `\` only.
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\");
    let junction = |link: &Path, target: &Path| {
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(plain(link))
            .arg(plain(target))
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
    let file = super::super::safe::open_no_follow(&link).unwrap();
    assert!(file.metadata().unwrap().file_type().is_symlink());
}

#[cfg(unix)]
#[test]
fn a_fifo_does_not_hang() {
    use std::sync::mpsc;
    use std::time::Duration;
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
        let opened = super::super::safe::open_no_follow(&fifo).is_ok();
        let _ = tx.send((c.files.len(), refused(&c, Refused::NotRegular), opened));
    });
    let (read, not_regular, opened) = rx
        .recv_timeout(Duration::from_secs(4))
        .expect("the reader hung on a FIFO");
    assert_eq!(read, 0);
    assert_eq!(not_regular, 2);
    assert!(opened);
}

#[cfg(unix)]
#[test]
fn a_claude_config_dir_others_can_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, mut places) = fake_home();
    let custom = places.home.join("custom-claude");
    write(&custom.join("CLAUDE.md"), b"Be brief.\n");
    fs::set_permissions(&custom, fs::Permissions::from_mode(0o777)).unwrap();
    places.claude_config_dir = Some(custom.clone());
    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty());
    assert_eq!(refused(&c, Refused::UnsafeFolder), 1);
    fs::set_permissions(&custom, fs::Permissions::from_mode(0o750)).unwrap();
    let c = collect(&places, &Limits::default());
    assert_eq!(names(&c), vec!["CLAUDE.md"]);
}

#[cfg(unix)]
#[test]
fn a_hard_linked_file_is_refused() {
    let (_dir, places) = fake_home();
    let memory = memory_dir(&places.home, "p");
    write(&memory.join("feedback_a.md"), FEEDBACK.as_bytes());
    fs::hard_link(memory.join("feedback_a.md"), places.home.join("other.md")).unwrap();
    let c = collect(&places, &Limits::default());
    assert!(c.files.is_empty());
    assert_eq!(refused(&c, Refused::HardLink), 1);
}

#[cfg(windows)]
#[test]
fn a_file_swapped_after_the_check_is_refused() {
    let (_dir, places) = fake_home();
    let a = places.home.join("a.md");
    let b = places.home.join("b.md");
    write(&a, b"one");
    write(&b, b"other text");
    let checked = fs::symlink_metadata(&a).unwrap();
    // The same file: its handle matches what was checked.
    let same = super::super::safe::open_no_follow(&a)
        .unwrap()
        .metadata()
        .unwrap();
    assert!(super::super::safe::same_regular_file(&checked, &same));
    // Another file opened in its place: refused.
    let swapped = super::super::safe::open_no_follow(&b)
        .unwrap()
        .metadata()
        .unwrap();
    assert!(!super::super::safe::same_regular_file(&checked, &swapped));
}
