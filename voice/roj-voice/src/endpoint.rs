//! When a spoken request is over: silence after speech, or the time limit.

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Turn {
    Listening,
    /// Speech was heard and then the silence lasted long enough.
    Ended,
    /// The request ran to the time limit.
    TimedOut,
    /// Nobody spoke before the silence limit passed; the wake was a false one.
    NoSpeech,
}

pub struct Endpointer {
    silence_limit: f32,
    max_secs: f32,
    elapsed: f32,
    silent_for: f32,
    heard_speech: bool,
}

impl Endpointer {
    pub fn new(silence_limit: f32, max_secs: f32) -> Self {
        Endpointer {
            silence_limit,
            max_secs,
            elapsed: 0.0,
            silent_for: 0.0,
            heard_speech: false,
        }
    }

    /// `secs` of audio just seen, `speech` whether the voice detector heard a voice in it.
    pub fn push(&mut self, secs: f32, speech: bool) -> Turn {
        self.elapsed += secs;
        if speech {
            self.heard_speech = true;
            self.silent_for = 0.0;
        } else {
            self.silent_for += secs;
        }
        if self.elapsed >= self.max_secs {
            return Turn::TimedOut;
        }
        if self.silent_for >= self.silence_limit {
            // Waiting for a first word may take longer than the pause allowed after one.
            if self.heard_speech {
                return Turn::Ended;
            }
            if self.silent_for >= self.silence_limit * 5.0 {
                return Turn::NoSpeech;
            }
        }
        Turn::Listening
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(e: &mut Endpointer, secs: f32, speech: bool, steps: usize) -> Turn {
        let mut last = Turn::Listening;
        for _ in 0..steps {
            last = e.push(secs, speech);
            if last != Turn::Listening {
                break;
            }
        }
        last
    }

    // Intent: a request ends after 0.8 s of silence or 30 s (docs/voice.md, Use step 2).
    #[test]
    fn ends_after_point_eight_seconds_of_silence_following_speech() {
        let mut e = Endpointer::new(0.8, 30.0);
        assert_eq!(feed(&mut e, 0.032, true, 50), Turn::Listening);
        assert_eq!(feed(&mut e, 0.032, false, 24), Turn::Listening); // 0.768 s
        assert_eq!(e.push(0.032, false), Turn::Ended); // 0.800 s
    }

    #[test]
    fn speech_during_the_pause_restarts_the_silence() {
        let mut e = Endpointer::new(0.8, 30.0);
        feed(&mut e, 0.032, true, 10);
        feed(&mut e, 0.032, false, 20);
        feed(&mut e, 0.032, true, 1);
        assert_eq!(feed(&mut e, 0.032, false, 24), Turn::Listening);
    }

    #[test]
    fn continuous_speech_stops_at_thirty_seconds() {
        let mut e = Endpointer::new(0.8, 30.0);
        assert_eq!(feed(&mut e, 0.5, true, 100), Turn::TimedOut);
    }

    #[test]
    fn a_wake_with_no_words_gives_up_instead_of_ending_a_turn() {
        let mut e = Endpointer::new(0.8, 30.0);
        assert_eq!(feed(&mut e, 0.032, false, 1000), Turn::NoSpeech);
    }
}
