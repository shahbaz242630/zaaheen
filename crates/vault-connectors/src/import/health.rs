//! Health information on a pasted line (ADR-125, founder decision s135).
//!
//! Answers from other AI apps can carry medical details, all ticked by
//! default. Health is the most
//! private kind of fact, so a line that mentions it is held back unticked
//! like a password, for the user to keep or drop on its own. Word-based and
//! English-only on purpose: a miss is still shown to the user, and a false
//! hit only costs a tick.

/// Single words that mark health information. Matched as whole words, so
/// "Spanish" never matches "pain". Business-ambiguous words ("patient",
/// "heart", "scan", "tablet", "height") are left out or only matched as
/// phrases.
const HEALTH_WORDS: [&str; 52] = [
    "doctor",
    "doctors",
    "gp",
    "physician",
    "hospital",
    "hospitalised",
    "hospitalized",
    "clinic",
    "diagnosis",
    "diagnosed",
    "medication",
    "medications",
    "medicine",
    "medicines",
    "medical",
    "prescription",
    "prescribed",
    "dosage",
    "vitamin",
    "symptom",
    "symptoms",
    "illness",
    "disease",
    "injury",
    "injured",
    "surgery",
    "therapist",
    "psychiatrist",
    "pain",
    "migraine",
    "migraines",
    "cholesterol",
    "diabetes",
    "diabetic",
    "asthma",
    "allergy",
    "allergies",
    "allergic",
    "cancer",
    "depression",
    "adhd",
    "autism",
    "pregnant",
    "pregnancy",
    "coronary",
    "cardiac",
    "mri",
    "bmi",
    "weighing",
    "weighs",
    "waist",
    "insulin",
];

/// Two-word phrases that mark health information where one word alone is
/// too common ("blood test", not "test").
const HEALTH_PHRASES: [&str; 8] = [
    "blood pressure",
    "blood test",
    "blood sugar",
    "heart attack",
    "heart condition",
    "mental health",
    "ct scan",
    "calcium scan",
];

/// `true` when the line looks like it carries health information.
#[must_use]
pub fn is_health_like(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    for (i, w) in words.iter().enumerate() {
        // "pain point(s)" and "weighing up" are everyday language, not health.
        let next = words.get(i + 1).map(String::as_str);
        if (w == "pain" && next.is_some_and(|n| n.starts_with("point")))
            || (w == "weighing" && next == Some("up"))
        {
            continue;
        }
        if HEALTH_WORDS.contains(&w.as_str()) {
            return true;
        }
    }
    let padded = format!(" {} ", words.join(" "));
    HEALTH_PHRASES
        .iter()
        .any(|p| padded.contains(&format!(" {p} ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_lines_are_caught() {
        for s in [
            "The user checks their blood pressure every week.",
            "The user's doctor suggested more vitamin D.",
            "The user has knee pain after running.",
            "The user weighs 70 kg.",
            "The user wants a smaller waist.",
            "The user had a calcium scan last spring.",
            "The user reads medical news.",
            "The user was diagnosed with ADHD in 2019.",
            "The user is allergic to peanuts.",
            "The user takes Insulin before meals.",
            "Blood test results came back normal.",
        ] {
            assert!(is_health_like(s), "{s:?}");
        }
    }

    #[test]
    fn ordinary_lines_are_not_caught() {
        for s in [
            "The user prefers short answers.",
            "The user is learning Spanish.",
            "The user wants research to cover customer pain points.",
            "The user found the main pain point in onboarding.",
            "The user is weighing up two job offers.",
            "The user wants a shelf at a height of 2 m.",
            "The user runs a container scanning tool.",
            "The user prefers a lightweight laptop.",
            "The user lives at the heart of the city.",
            "The user uses a text editor.",
            "",
        ] {
            assert!(!is_health_like(s), "{s:?}");
        }
    }
}
