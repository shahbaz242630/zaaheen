//! A file line in two forms: the cleaned text that every structure decision
//! reads (so an invisible character cannot hide a fence or a heading), and
//! the raw text that is imported (so the paste reader sees, and flags, the
//! hidden characters; Rules File Backdoor, s137 review).

use super::super::flags::hidden_mask;

/// One line of a file.
#[derive(Debug, Clone)]
pub(super) struct RawLine {
    /// Every character as written.
    chars: Vec<char>,
    /// Whether `clean_hidden` keeps each character.
    keep: Vec<bool>,
    /// The kept characters.
    clean: String,
    /// For each byte offset in `clean` that starts a character, the index
    /// of that character in `chars` (one entry per kept character).
    clean_starts: Vec<(usize, usize)>,
}

impl RawLine {
    pub(super) fn new(raw: &str) -> Self {
        let chars: Vec<char> = raw.chars().collect();
        let keep = hidden_mask(raw);
        Self::from_parts(chars, keep)
    }

    fn from_parts(chars: Vec<char>, keep: Vec<bool>) -> Self {
        let mut clean = String::new();
        let mut clean_starts = Vec::new();
        for (i, (c, k)) in chars.iter().zip(&keep).enumerate() {
            if *k {
                clean_starts.push((clean.len(), i));
                clean.push(*c);
            }
        }
        Self {
            chars,
            keep,
            clean,
            clean_starts,
        }
    }

    /// The cleaned text.
    pub(super) fn clean(&self) -> &str {
        &self.clean
    }

    /// The raw index of the kept character at `clean` byte offset `at`
    /// (the end of the line for the end of `clean`).
    fn raw_index(&self, at: usize) -> usize {
        let k = self.clean_starts.partition_point(|(b, _)| *b < at);
        self.clean_starts
            .get(k)
            .map_or(self.chars.len(), |(_, i)| *i)
    }

    /// The raw text of the cleaned range `start..end` (byte offsets in
    /// [`Self::clean`]). Hidden characters of the rest of the line are
    /// kept too, at the edges, so a hidden character next to a list mark
    /// or a quote mark still reaches the paste reader's flag.
    pub(super) fn raw_slice(&self, start: usize, end: usize) -> String {
        let (a, b) = (self.raw_index(start), self.raw_index(end));
        let hidden = |range: std::ops::Range<usize>| -> String {
            range
                .filter(|i| !self.keep[*i])
                .map(|i| self.chars[i])
                .collect()
        };
        let mut out = hidden(0..a);
        out.extend(&self.chars[a..b]);
        out.push_str(&hidden(b..self.chars.len()));
        out
    }

    /// The raw text of `part`, a slice of [`Self::clean`].
    pub(super) fn raw_of(&self, part: &str) -> String {
        let start = offset_in(&self.clean, part);
        self.raw_slice(start, start + part.len())
    }

    /// The line with only the cleaned ranges given kept (hidden characters
    /// all stay, for the flag). `ranges` must be sorted and not overlap.
    pub(super) fn select(&self, ranges: &[(usize, usize)]) -> Self {
        let mut keep_char = vec![false; self.chars.len()];
        for (i, k) in self.keep.iter().enumerate() {
            if !k {
                keep_char[i] = true;
            }
        }
        // `ranges` are sorted and apart (one cursor; a search per character
        // was quadratic on a line full of comments).
        let mut r = 0;
        for (b, i) in &self.clean_starts {
            while ranges.get(r).is_some_and(|(_, end)| end <= b) {
                r += 1;
            }
            if ranges.get(r).is_some_and(|(start, _)| start <= b) {
                keep_char[*i] = true;
            }
        }
        let mut chars = Vec::new();
        let mut keep = Vec::new();
        for (i, k) in keep_char.iter().enumerate() {
            if *k {
                chars.push(self.chars[i]);
                keep.push(self.keep[i]);
            }
        }
        Self::from_parts(chars, keep)
    }
}

/// Byte offset of `part` inside `whole` (`part` must be a slice of it;
/// otherwise 0, which only widens what is imported raw).
pub(super) fn offset_in(whole: &str, part: &str) -> usize {
    let (w, p) = (whole.as_ptr() as usize, part.as_ptr() as usize);
    if p >= w && p + part.len() <= w + whole.len() {
        p - w
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_slices_keep_hidden_characters_at_the_edges() {
        let line = RawLine::new("\u{200B}- ta\u{200B}sk one");
        assert_eq!(line.clean(), "- task one");
        let item = &line.clean()[2..];
        assert_eq!(line.raw_of(item), "\u{200B}ta\u{200B}sk one");
        let sel = line.select(&[(0, 2), (7, 10)]);
        assert_eq!(sel.clean(), "- one");
    }
}
