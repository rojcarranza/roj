//! Reading a spoken answer to a permission question. Anything but a clear yes is no.

const YES: [&str; 6] = ["yes", "yeah", "yep", "sure", "go ahead", "do it"];

pub fn is_clear_yes(transcript: &str) -> bool {
    let cleaned: String = transcript
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let text = words.join(" ");
    if words.is_empty() {
        return false;
    }
    if words.iter().any(|w| {
        matches!(
            *w,
            "no" | "not" | "dont" | "stop" | "cancel" | "nope" | "never"
        )
    }) {
        return false;
    }
    YES.iter()
        .any(|y| text == *y || text == format!("{y} please"))
}

#[cfg(test)]
mod tests {
    use super::is_clear_yes;

    // Intent: permission prompts are asked aloud and anything but a clear yes is no (docs/voice.md, Use step 4).
    #[test]
    fn only_a_short_plain_yes_allows() {
        for yes in ["Yes.", "yes please", "Yeah", "Go ahead.", "do it"] {
            assert!(is_clear_yes(yes), "{yes}");
        }
        for no in [
            "",
            "no",
            "yes no",
            "I guess so",
            "not yes",
            "yes but only the first file please",
            "maybe",
            "Yesterday",
            "stop, yes",
        ] {
            assert!(!is_clear_yes(no), "{no}");
        }
    }

    // Intent: anything but a clear yes is no, silence included (docs/voice.md, Use step 4).
    #[test]
    fn of_every_answer_up_to_four_words_only_a_plain_yes_allows() {
        const WORDS: [&str; 19] = [
            "yes", "yeah", "yep", "sure", "go", "ahead", "do", "it", "please", "no", "not",
            "don't", "stop", "cancel", "nope", "never", "maybe", "but", "the",
        ];
        const PLAIN: [&str; 12] = [
            "yes",
            "yes please",
            "yeah",
            "yeah please",
            "yep",
            "yep please",
            "sure",
            "sure please",
            "go ahead",
            "go ahead please",
            "do it",
            "do it please",
        ];
        assert!(!is_clear_yes(""));
        let mut said: Vec<String> = vec![String::new()];
        let mut allowed = 0;
        for _ in 0..4 {
            said = said
                .iter()
                .flat_map(|s| WORDS.map(|w| format!("{s} {w}").trim_start().to_string()))
                .collect();
            for s in &said {
                let plain = PLAIN.contains(&s.as_str());
                allowed += usize::from(plain);
                assert_eq!(is_clear_yes(s), plain, "{s}");
                // The same words as a transcriber writes them: capitals, commas, a full stop.
                let written = format!("{}.", s.to_uppercase().replace(' ', ", "));
                assert_eq!(is_clear_yes(&written), plain, "{written}");
            }
        }
        assert_eq!(allowed, PLAIN.len());
    }
}
