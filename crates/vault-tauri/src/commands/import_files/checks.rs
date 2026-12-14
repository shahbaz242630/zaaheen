//! The coding-tools reader's pure decisions (ADR-SEC-059 items 2-5): which
//! attributes refuse an entry, which flags open a file, how bytes become
//! text, and what a Claude Code project folder is called. No I/O here, so
//! every rule has a unit test on every OS.

use std::path::Path;

/// Windows `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS`: reading downloads it.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub const WIN_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
/// Windows `FILE_ATTRIBUTE_RECALL_ON_OPEN`: opening downloads it.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub const WIN_RECALL_ON_OPEN: u32 = 0x0004_0000;
/// Windows `FILE_ATTRIBUTE_OFFLINE`: the data is not on this computer.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub const WIN_OFFLINE: u32 = 0x1000;
/// Windows `FILE_FLAG_OPEN_REPARSE_POINT`: open a link itself, never its
/// target.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub const WIN_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// macOS `SF_DATALESS`: an iCloud or File Provider placeholder (macOS 14+).
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub const MAC_SF_DATALESS: u32 = 0x4000_0000;

/// Whether Windows attributes mark an online-only (cloud) entry, which
/// touching would download. OneDrive's local files are reparse points too,
/// so the reparse bit alone is not a refusal; these three are.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[must_use]
pub fn windows_cloud_only(attributes: u32) -> bool {
    attributes & (WIN_RECALL_ON_DATA_ACCESS | WIN_RECALL_ON_OPEN | WIN_OFFLINE) != 0
}

/// Whether macOS `st_flags` mark a dataless (cloud placeholder) entry.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
#[must_use]
pub fn mac_dataless(st_flags: u32) -> bool {
    st_flags & MAC_SF_DATALESS != 0
}

/// The `open(2)` flags of every read: `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC`
/// (no link followed, no FIFO hang, no handle leaked to a child).
///
/// Hard-coded per OS and architecture because `libc` is not a dependency of
/// this crate; the values are the kernels' own (Linux `asm-generic/fcntl.h`
/// and `arm64`/`arm` `asm/fcntl.h`, Darwin `sys/fcntl.h`). The tests prove
/// them by behaviour: a link is refused and a FIFO opens without waiting.
/// `None` on any other Unix: the reader then opens nothing (fail closed).
#[cfg(unix)]
#[must_use]
pub const fn unix_open_flags() -> Option<i32> {
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "aarch64", target_arch = "arm")
    ))]
    {
        // O_NOFOLLOW 0o100000 on arm and arm64; O_NONBLOCK, O_CLOEXEC generic.
        Some(0o100_000 | 0o4_000 | 0o2_000_000)
    }
    #[cfg(all(
        any(target_os = "linux", target_os = "android"),
        any(target_arch = "x86_64", target_arch = "x86", target_arch = "riscv64")
    ))]
    {
        // asm-generic: O_NOFOLLOW 0o400000, O_NONBLOCK 0o4000, O_CLOEXEC 0o2000000.
        Some(0o400_000 | 0o4_000 | 0o2_000_000)
    }
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        // Darwin: O_NOFOLLOW 0x100, O_NONBLOCK 0x4, O_CLOEXEC 0x1000000.
        Some(0x100 | 0x4 | 0x0100_0000)
    }
    #[cfg(not(any(
        all(
            any(target_os = "linux", target_os = "android"),
            any(
                target_arch = "aarch64",
                target_arch = "arm",
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "riscv64"
            )
        ),
        target_os = "macos",
        target_os = "ios"
    )))]
    {
        None
    }
}

/// Whether `child` (canonical) lies inside `root` (canonical), compared
/// component by component (`C:\a\bc` is not inside `C:\a\b`).
#[must_use]
pub fn inside(root: &Path, child: &Path) -> bool {
    child.starts_with(root)
}

/// The text of a file: UTF-8 (a BOM allowed) or UTF-16 with a BOM. A NUL
/// anywhere, invalid UTF-8, or a broken UTF-16 sequence gives `None`: the
/// file is left out, never guessed at (ADR-SEC-059 item 5).
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return utf8(rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, u16::from_be_bytes);
    }
    utf8(bytes)
}

fn utf8(bytes: &[u8]) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let pairs = bytes.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return None;
    }
    let units = pairs.map(|c| unit([c[0], c[1]]));
    let text: String = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()?;
    (!text.contains('\0')).then_some(text)
}

/// How Claude Code names a folder after a path: every character that is
/// not an ASCII letter or digit becomes `-` (`C:\Users\me` gives
/// `C--Users-me`, `/home/me` gives `-home-me`).
#[must_use]
pub fn encode_path(path: &str) -> String {
    path.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The name given to notes Claude Code kept for the home folder itself.
pub const HOME_PROJECT: &str = "home";

/// The project a Claude Code notes folder belongs to, for ordering and for
/// naming a left-out note, without the user's home folder in it (the
/// account name would otherwise reach the screen and the vault). The path
/// cannot be recovered exactly from the folder name, so: the home folder's
/// encoded form (`encoded_home`, from [`encode_path`]) is dropped from the
/// front, any case (`C--Users-alice-code-app` gives `code-app`); any other
/// folder gives its last two `-`-separated parts (`D--work-stuff-app` gives
/// `stuff-app`); the home folder itself gives [`HOME_PROJECT`]. Never empty while the folder name has a letter or digit.
#[must_use]
pub fn project_name(folder: &str, encoded_home: &str) -> String {
    let n = encoded_home.len();
    let home_prefixed = n > 0
        && encoded_home.chars().any(|c| c.is_ascii_alphanumeric())
        && folder
            .get(..n)
            .is_some_and(|head| head.eq_ignore_ascii_case(encoded_home));
    if home_prefixed {
        let after = folder.get(n..).unwrap_or("");
        // Only at a part boundary: `-home-alicex` is not under `-home-alice`.
        if after.is_empty() {
            return HOME_PROJECT.to_string();
        }
        if after.starts_with('-') {
            let rest = after.trim_matches('-');
            if !rest.is_empty() {
                return rest.to_string();
            }
        }
    }
    let parts: Vec<&str> = folder.split('-').filter(|p| !p.is_empty()).collect();
    let tail = parts[parts.len().saturating_sub(2)..].join("-");
    if tail.is_empty() {
        folder.to_string()
    } else {
        tail
    }
}

/// Whether a notes-folder entry is a note: a `.md` file that is not the
/// `MEMORY.md` index (any case).
#[must_use]
pub fn is_note_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".md") && lower != "memory.md" && lower.len() > ".md".len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn each_cloud_attribute_refuses_and_plain_reparse_does_not() {
        assert!(windows_cloud_only(WIN_RECALL_ON_DATA_ACCESS));
        assert!(windows_cloud_only(WIN_RECALL_ON_OPEN));
        assert!(windows_cloud_only(WIN_OFFLINE));
        assert!(windows_cloud_only(0x20 | WIN_OFFLINE));
        // FILE_ATTRIBUTE_REPARSE_POINT (0x400) + ARCHIVE (0x20) +
        // PINNED (0x80000): a OneDrive file kept on this computer.
        assert!(!windows_cloud_only(0x400 | 0x20 | 0x0008_0000));
        assert!(!windows_cloud_only(0));
    }

    #[test]
    fn mac_dataless_flag_refuses_only_itself() {
        assert!(mac_dataless(MAC_SF_DATALESS));
        assert!(mac_dataless(MAC_SF_DATALESS | 0x8000));
        // UF_HIDDEN, SF_ARCHIVED: not placeholders.
        assert!(!mac_dataless(0x8000 | 0x0001_0000));
        assert!(!mac_dataless(0));
    }

    #[test]
    fn the_reparse_flag_is_windows_own_value() {
        assert_eq!(WIN_OPEN_REPARSE_POINT, 2_097_152);
    }

    #[cfg(unix)]
    #[test]
    fn this_unix_has_open_flags() {
        // Every OS the app builds for must have them; a missing arm would
        // silently read nothing at all.
        assert!(unix_open_flags().is_some());
    }

    #[test]
    fn inside_is_component_wise() {
        let root = PathBuf::from("/home/me/.claude");
        assert!(inside(&root, &root.join("CLAUDE.md")));
        assert!(inside(&root, &root.join("projects").join("p").join("x.md")));
        assert!(!inside(&root, Path::new("/home/me/.claude-evil/x.md")));
        assert!(!inside(&root, Path::new("/home/me/x.md")));
    }

    #[test]
    fn utf8_with_and_without_bom() {
        assert_eq!(decode(b"hello").as_deref(), Some("hello"));
        assert_eq!(decode(b"\xEF\xBB\xBFhello").as_deref(), Some("hello"));
        assert_eq!(decode("caf\u{e9}".as_bytes()).as_deref(), Some("caf\u{e9}"));
        assert_eq!(decode(b"").as_deref(), Some(""));
    }

    #[test]
    fn utf16_both_byte_orders() {
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("hi \u{1F600}".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(&le).as_deref(), Some("hi \u{1F600}"));
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("hi".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        assert_eq!(decode(&be).as_deref(), Some("hi"));
    }

    #[test]
    fn nul_invalid_and_broken_are_refused() {
        assert_eq!(decode(b"a\0b"), None);
        assert_eq!(decode(b"\xEF\xBB\xBFa\0"), None);
        assert_eq!(decode(b"\xFF\xFEa"), None, "odd UTF-16 length");
        assert_eq!(decode(&[0xFF, 0xFE, 0x00, 0xD8]), None, "lone surrogate");
        assert_eq!(decode(&[0xFF, 0xFE, 0x00, 0x00]), None, "UTF-16 NUL");
        assert_eq!(decode(b"\xC3\x28"), None, "invalid UTF-8");
        // UTF-32 LE: a UTF-16 LE BOM followed by NULs.
        assert_eq!(decode(&[0xFF, 0xFE, 0, 0, b'a', 0, 0, 0]), None);
        // UTF-16 without a BOM is not guessed: it has NULs.
        assert_eq!(decode(&[b'h', 0, b'i', 0]), None);
    }

    #[test]
    fn encoding_matches_claude_code() {
        assert_eq!(encode_path("C:\\Users\\alice"), "C--Users-alice");
        assert_eq!(encode_path("/home/alice"), "-home-alice");
        assert_eq!(encode_path("/Users/a.b c"), "-Users-a-b-c");
        assert_eq!(encode_path("/home/\u{e9}"), "-home--");
    }

    #[test]
    fn project_names_drop_the_home_folder() {
        let win = encode_path("C:\\Users\\alice");
        assert_eq!(project_name("C--Users-alice-code-app", &win), "code-app");
        assert_eq!(project_name("c--users-ALICE-code-app", &win), "code-app");
        let unix = encode_path("/home/alice");
        assert_eq!(project_name("-home-alice-code-app", &unix), "code-app");
        assert_eq!(project_name("-home-alice-x", &unix), "x");
        // Not under the home folder: the last two parts, never the user.
        assert_eq!(project_name("D--work-stuff-app", &win), "stuff-app");
        assert_eq!(project_name("-home-alicex-app", &unix), "alicex-app");
        // The home folder itself: never the account name.
        assert_eq!(project_name("C--Users-alice", &win), HOME_PROJECT);
        assert_eq!(project_name("-home-alice", &unix), HOME_PROJECT);
        assert_eq!(project_name("plain", &win), "plain");
        assert_eq!(project_name("---", &win), "---");
        assert_eq!(project_name("", &win), "");
        assert_eq!(project_name("x", ""), "x");
    }

    #[test]
    fn note_names() {
        assert!(is_note_name("feedback_tests.md"));
        assert!(is_note_name("User.MD"));
        assert!(!is_note_name("MEMORY.md"));
        assert!(!is_note_name("memory.md"));
        assert!(!is_note_name(".md"));
        assert!(!is_note_name("notes.txt"));
        assert!(!is_note_name(".env"));
    }
}
