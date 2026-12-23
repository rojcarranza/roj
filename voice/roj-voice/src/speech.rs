//! Speaking with the macOS `say` program, a sentence at a time.
use std::process::{Child, Command, Stdio};

/// Split off finished sentences, returning them and the unfinished rest.
pub fn take_sentences(buffer: &str) -> (Vec<String>, String) {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = buffer.char_indices().collect();
    for (i, &(pos, c)) in chars.iter().enumerate() {
        if !matches!(c, '.' | '!' | '?' | '\n') {
            continue;
        }
        let next = chars.get(i + 1).map(|&(_, n)| n);
        // "3.5" and "SKILL.md" stay whole: a stop counts only once the next character is seen
        // and is white space. The last sentence of an answer is flushed when the turn ends.
        if matches!(c, '.' | '!' | '?') && !next.is_some_and(char::is_whitespace) {
            continue;
        }
        let end = pos + c.len_utf8();
        let s = buffer[start..end].trim();
        if !s.is_empty() {
            out.push(s.to_string());
        }
        start = end;
    }
    (out, buffer[start..].to_string())
}

/// What goes to `say`: markdown marks and code fences are noise when spoken.
pub fn spoken_text(sentence: &str) -> String {
    sentence
        .replace("```", " ")
        .chars()
        .filter(|c| !matches!(c, '*' | '`' | '#' | '_'))
        .collect::<String>()
        .trim()
        .to_string()
}

pub struct Speaker {
    voice: Option<String>,
    current: Option<Child>,
    queue: Vec<String>,
}

impl Speaker {
    pub fn new(voice: Option<String>) -> Self {
        Speaker {
            voice,
            current: None,
            queue: Vec::new(),
        }
    }

    pub fn say(&mut self, sentence: &str) {
        let text = spoken_text(sentence);
        if !text.is_empty() {
            self.queue.push(text);
            self.pump();
        }
    }

    /// Start the next queued sentence when the last has finished.
    pub fn pump(&mut self) {
        if let Some(child) = &mut self.current {
            if matches!(child.try_wait(), Ok(None)) {
                return;
            }
            self.current = None;
        }
        if self.queue.is_empty() {
            return;
        }
        let text = self.queue.remove(0);
        let mut cmd = Command::new("say");
        if let Some(v) = &self.voice {
            cmd.args(["-v", v]);
        }
        cmd.arg("--")
            .arg(text)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        self.current = cmd.spawn().ok();
    }

    pub fn is_speaking(&mut self) -> bool {
        self.pump();
        self.current.is_some() || !self.queue.is_empty()
    }

    /// Stop at once and drop what was waiting: the wake word interrupts speech.
    pub fn stop(&mut self) {
        self.queue.clear();
        if let Some(mut child) = self.current.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

pub fn chime() {
    let _ = Command::new("afplay")
        .arg("/System/Library/Sounds/Glass.aiff")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: the first sentence is spoken as soon as it arrives (docs/voice.md, Use step 3).
    #[test]
    fn a_sentence_is_released_when_the_next_word_shows_it_ended() {
        let (done, rest) = take_sentences("It is sunny. Tomorrow rain");
        assert_eq!(done, ["It is sunny."]);
        assert_eq!(rest, " Tomorrow rain");
        let (done, rest) = take_sentences(&format!("{rest} is likely! Bring"));
        assert_eq!(done, ["Tomorrow rain is likely!"]);
        assert_eq!(rest, " Bring");
    }

    // Intent: numbers and file names are not misread (3.5 and SKILL.md stay whole).
    #[test]
    fn a_stop_at_the_end_of_a_chunk_waits_for_the_next_character() {
        let (done, rest) = take_sentences("It is 3.");
        assert!(done.is_empty());
        let (done, rest) = take_sentences(&format!("{rest}5 degrees"));
        assert!(done.is_empty());
        assert_eq!(rest, "It is 3.5 degrees");
        let (done, _) = take_sentences("Open SKILL.");
        assert!(done.is_empty());
    }

    #[test]
    fn markdown_marks_are_not_read_aloud() {
        assert_eq!(spoken_text("**Done**: ran `ls`."), "Done: ran ls.");
    }
}
