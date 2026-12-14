//! Markdown pieces shared by instruction files and auto-memory notes:
//! inline marks, list markers, block quotes and headings.

/// Longest link looked for, in bytes.
const MAX_LINK_BYTES: usize = 512;

/// Where the links of a text are, found in one pass (a scan per `[` was
/// quadratic on a line of brackets): each `[`'s matching `]`, and the next
/// `)` after every position.
pub(super) struct Links {
    close: Vec<usize>,
    next_paren: Vec<usize>,
}

impl Links {
    pub(super) fn new(s: &str) -> Self {
        let b = s.as_bytes();
        let mut close = vec![usize::MAX; b.len()];
        let mut open = Vec::new();
        for (i, c) in b.iter().enumerate() {
            match c {
                b'[' => open.push(i),
                b']' => {
                    if let Some(o) = open.pop() {
                        close[o] = i;
                    }
                }
                _ => {}
            }
        }
        let mut next_paren = vec![usize::MAX; b.len() + 1];
        for i in (0..b.len()).rev() {
            next_paren[i] = if b[i] == b')' { i } else { next_paren[i + 1] };
        }
        Self { close, next_paren }
    }

    /// The `]` of `[text](url)` starting at byte `at`, and the link's end
    /// (exclusive), when it is one of at most [`MAX_LINK_BYTES`].
    pub(super) fn at(&self, s: &str, at: usize) -> Option<(usize, usize)> {
        let close = *self.close.get(at)?;
        if close == usize::MAX || s.as_bytes().get(close + 1) != Some(&b'(') {
            return None;
        }
        let paren = *self.next_paren.get(close + 2)?;
        if paren == usize::MAX || paren + 1 - at > MAX_LINK_BYTES {
            return None;
        }
        Some((close, paren + 1))
    }
}

/// A Markdown heading: 1-6 `#` then a space or the end of the line.
pub(super) fn is_heading(t: &str) -> bool {
    let hashes = t.chars().take_while(|c| *c == '#').count();
    (1..=6).contains(&hashes) && t[hashes..].chars().next().map_or(true, char::is_whitespace)
}

/// The text of a list item (`-`, `*`, `+`, `•`, `1.`, `1)`), its checkbox
/// (`[ ]`, `[x]`) removed; `None` for a line that is not a list item.
pub(super) fn list_item(t: &str) -> Option<&str> {
    let rest = ["- ", "* ", "+ ", "• "]
        .iter()
        .find_map(|m| t.strip_prefix(m))
        .or_else(|| {
            // At most three digits, as the paste reader: "2015. Moved to
            // Dubai" keeps its year.
            let digits = t.chars().take_while(char::is_ascii_digit).count();
            if (1..=3).contains(&digits) {
                let r = &t[digits..];
                r.strip_prefix(". ").or_else(|| r.strip_prefix(") "))
            } else {
                None
            }
        })
        .or_else(|| (matches!(t, "-" | "*" | "+")).then_some(""))?;
    let rest = rest.trim_start();
    let rest = ["[ ] ", "[x] ", "[X] "]
        .iter()
        .find_map(|c| rest.strip_prefix(c))
        .unwrap_or(rest);
    Some(rest.trim())
}

/// A block quote's text (`> text`, `>> text`), its callout marker
/// (`[!NOTE]`) removed. `false` and the line as is when it is not quoted.
pub(super) fn quote_body(line: &str) -> (bool, &str) {
    let mut rest = line.trim_start();
    if !rest.starts_with('>') {
        return (false, line);
    }
    while let Some(r) = rest.strip_prefix('>') {
        rest = r.strip_prefix(' ').unwrap_or(r).trim_start();
    }
    if let Some(r) = rest.strip_prefix("[!") {
        if let Some(end) = r.find(']') {
            if r[..end].chars().all(|c| c.is_ascii_alphabetic()) {
                rest = r[end + 1..].trim_start_matches(['+', '-']).trim_start();
            }
        }
    }
    (true, rest)
}

/// Inline Markdown removed: pictures and badges go, `[text](url)` keeps its
/// text, `**x**`, `__x__` and `*x*` lose their marks. Code spans
/// (backticks) are kept exactly. Runs of whitespace become one space.
pub(super) fn clean_inline(text: &str) -> String {
    let mut out = String::new();
    // Odd pieces are inside backticks.
    for (i, piece) in split_code_spans(text).iter().enumerate() {
        if i % 2 == 1 {
            out.push_str(piece);
        } else {
            out.push_str(&links_to_text(piece));
        }
    }
    // Emphasis may wrap a code span (`**No `x` here**`), so marks are
    // matched across the whole line, never inside a code span.
    let out = strip_pairs(&out, "**");
    let out = strip_pairs(&out, "__");
    let out = strip_pairs(&out, "*");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Byte ranges of the code spans in `s`.
pub(super) fn code_ranges(s: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut at = 0;
    for (i, piece) in split_code_spans(s).iter().enumerate() {
        if i % 2 == 1 {
            ranges.push((at, at + piece.len()));
        }
        at += piece.len();
    }
    ranges
}

/// Split at backtick code spans: even pieces are prose, odd pieces are
/// code (with their backticks). An unmatched backtick is prose.
fn split_code_spans(text: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut rest = text;
    while let Some(open) = rest.find('`') {
        let run = rest[open..].chars().take_while(|c| *c == '`').count();
        let ticks = &rest[open..open + run];
        let after = &rest[open + run..];
        match after.find(ticks) {
            Some(close) => {
                if let Some(prose) = pieces.last_mut() {
                    prose.push_str(&rest[..open]);
                }
                pieces.push(rest[open..open + run + close + run].to_string());
                pieces.push(String::new());
                rest = &after[close + run..];
            }
            None => {
                if let Some(prose) = pieces.last_mut() {
                    prose.push_str(&rest[..open + run]);
                }
                rest = after;
            }
        }
    }
    if let Some(prose) = pieces.last_mut() {
        prose.push_str(rest);
    }
    pieces
}

/// `![alt](url)` and `[![badge](img)](url)` removed; `[text](url)` → text.
fn links_to_text(s: &str) -> String {
    let links = Links::new(s);
    let b = s.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut pos = 0;
    while let Some(off) = s[pos..].find('[') {
        let open = pos + off;
        match links.at(s, open) {
            Some((close, end)) => {
                let image = open > copied && b[open - 1] == b'!';
                out.push_str(&s[copied..if image { open - 1 } else { open }]);
                let label = &s[open + 1..close];
                if !image && !label.contains("![") {
                    out.push_str(&links_to_text(label));
                }
                copied = end;
                pos = end;
            }
            None => pos = open + 1,
        }
    }
    out.push_str(&s[copied..]);
    out
}

/// Whether byte `at` is inside one of the sorted `ranges`.
pub(super) fn in_ranges(ranges: &[(usize, usize)], at: usize) -> bool {
    let i = ranges.partition_point(|(_, end)| *end <= at);
    ranges.get(i).is_some_and(|(start, _)| *start <= at)
}

/// Remove emphasis marks `mark x mark`: the opening mark is followed by a
/// non-space and not preceded by a letter or digit, the closing mark is
/// preceded by a non-space and not followed by a letter or digit. So
/// `2 * 3 * 4` and `snake_case_name` keep theirs.
fn strip_pairs(s: &str, mark: &str) -> String {
    let code = code_ranges(s);
    let in_code = |at: usize| in_ranges(&code, at);
    let mut out = String::new();
    let mut from = 0; // bytes of `s` already copied to `out`
    let mut search = 0;
    while let Some(open) = find_mark(s, search, mark, &in_code, true) {
        let inner = open + mark.len();
        let Some(close) = find_mark(s, inner, mark, &in_code, false) else {
            break;
        };
        out.push_str(&s[from..open]);
        out.push_str(&s[inner..close]);
        from = close + mark.len();
        search = from;
    }
    out.push_str(&s[from..]);
    out
}

/// The next opening (or closing) `mark` at or after `start`, outside code.
fn find_mark(
    s: &str,
    start: usize,
    mark: &str,
    in_code: &dyn Fn(usize) -> bool,
    opening: bool,
) -> Option<usize> {
    let mark_char = mark.chars().next();
    let mut from = start;
    while let Some(pos) = s[from..].find(mark) {
        let at = from + pos;
        let prev = s[..at].chars().last();
        let next = s[at + mark.len()..].chars().next();
        let ok = if opening {
            !prev.is_some_and(char::is_alphanumeric)
                && prev != mark_char
                && next.is_some_and(|c| !c.is_whitespace() && Some(c) != mark_char)
        } else {
            at > start
                && prev.is_some_and(|c| !c.is_whitespace())
                && !next.is_some_and(char::is_alphanumeric)
                && next != mark_char
        };
        if ok && !in_code(at) {
            return Some(at);
        }
        from = at + mark.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_marks_go_and_code_stays() {
        assert_eq!(
            clean_inline("**Always** run `cargo fmt`"),
            "Always run `cargo fmt`"
        );
        assert_eq!(
            clean_inline("Use __bold__ and *soft* words"),
            "Use bold and soft words"
        );
        assert_eq!(clean_inline("Keep `**raw**` as is"), "Keep `**raw**` as is");
        assert_eq!(clean_inline("**No `x` here.** Done"), "No `x` here. Done");
        assert_eq!(clean_inline("`a*` and `*b`"), "`a*` and `*b`");
        assert_eq!(clean_inline("2 * 3 * 4 is 24"), "2 * 3 * 4 is 24");
        assert_eq!(
            clean_inline("Name it snake_case_name"),
            "Name it snake_case_name"
        );
        assert_eq!(
            clean_inline("See [the guide](https://x.y/z) first"),
            "See the guide first"
        );
        assert_eq!(clean_inline("Logo ![logo](a.png) here"), "Logo here");
        assert_eq!(
            clean_inline("[![CI](b.svg)](https://ci) Tests pass"),
            "Tests pass"
        );
        assert_eq!(
            clean_inline("Odd ` tick and [bracket"),
            "Odd ` tick and [bracket"
        );
    }

    #[test]
    fn list_items_and_checkboxes() {
        assert_eq!(list_item("- [ ] write tests"), Some("write tests"));
        assert_eq!(list_item("* [x] done"), Some("done"));
        assert_eq!(list_item("12) twelve"), Some("twelve"));
        assert_eq!(list_item("Plain text"), None);
        assert_eq!(list_item("-not a list"), None);
    }

    #[test]
    fn quotes_and_callouts_unwrap() {
        assert_eq!(quote_body("> > deep"), (true, "deep"));
        assert_eq!(quote_body("> [!NOTE] Mind this"), (true, "Mind this"));
        assert_eq!(quote_body("  text"), (false, "  text"));
    }
}
