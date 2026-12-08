//! The leading date of a pasted line (ADR-125 D-4).
//!
//! Accepted forms: `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYY-MM` (= the 1st),
//! `D Month YYYY`, `Month D, YYYY` (English month names, full or short).
//! `unknown`, `n/a`, `none`, `no date` or an empty bracket mean "no date".
//! A date before 1900 is not a date (the text stays as written).

use chrono::NaiveDate;

/// The earliest date accepted as real.
fn earliest() -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(1900, 1, 1)
}

/// What the text in a date position turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateField {
    /// A real date.
    Date(NaiveDate),
    /// An explicit "no date" marker (`unknown`, `n/a`, empty).
    Unknown,
    /// Not a date at all: the text belongs to the fact.
    NotADate,
}

/// Read `raw` as a date field.
#[must_use]
pub fn read_date(raw: &str) -> DateField {
    let s = raw.trim().trim_end_matches(['.', ',']).trim();
    let lower = s.to_ascii_lowercase();
    if lower.is_empty()
        || matches!(
            lower.as_str(),
            "unknown" | "n/a" | "na" | "none" | "no date" | "date unknown" | "undated" | "-"
        )
    {
        return DateField::Unknown;
    }
    match parse_date(s) {
        Some(d) if earliest().is_some_and(|e| d >= e) => DateField::Date(d),
        _ => DateField::NotADate,
    }
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    const FULL: [&str; 6] = [
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%d %B %Y",
        "%B %d, %Y",
        "%d %b %Y",
        "%b %d, %Y",
    ];
    for f in FULL {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) {
            return Some(d);
        }
    }
    // `YYYY-MM` = the first of that month. Exactly 7 characters, so a full
    // date that failed above is never read as a month.
    if s.len() == 7 && s.as_bytes().get(4) == Some(&b'-') {
        return NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d").ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> DateField {
        DateField::Date(NaiveDate::from_ymd_opt(y, m, day).unwrap())
    }

    #[test]
    fn every_accepted_form_reads_as_a_date() {
        assert_eq!(read_date("2025-03-14"), d(2025, 3, 14));
        assert_eq!(read_date("2025/03/14"), d(2025, 3, 14));
        assert_eq!(read_date("2025-03"), d(2025, 3, 1));
        assert_eq!(read_date("14 March 2025"), d(2025, 3, 14));
        assert_eq!(read_date("March 14, 2025"), d(2025, 3, 14));
        assert_eq!(read_date("14 Mar 2025"), d(2025, 3, 14));
        assert_eq!(read_date("Mar 14, 2025"), d(2025, 3, 14));
        assert_eq!(read_date(" 2025-03-14 "), d(2025, 3, 14));
    }

    #[test]
    fn no_date_markers_read_as_unknown() {
        for s in [
            "",
            "unknown",
            "Unknown",
            "N/A",
            "none",
            "no date",
            "date unknown",
            "-",
        ] {
            assert_eq!(read_date(s), DateField::Unknown, "{s:?}");
        }
    }

    #[test]
    fn other_text_is_not_a_date() {
        for s in [
            "Work",
            "2025-13-01",
            "2025-02-30",
            "1850-01-01",
            "TODO",
            "v2",
        ] {
            assert_eq!(read_date(s), DateField::NotADate, "{s:?}");
        }
    }
}
