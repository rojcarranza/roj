//! Wake, capture, end of turn: the one path both the listener and `replay` take, so a replayed
//! clip reaches speech to text exactly as live audio does: the request is the audio from just
//! before the wake phrase's first sound, so the phrase itself travels with it. The endpointer hears only what follows the wake.
use crate::endpoint::{Endpointer, Turn};
use crate::engines::{Detector, SAMPLE_RATE, Spotter, VAD_WINDOW};
use std::collections::VecDeque;
use std::time::Instant;

pub enum Output {
    /// The wake phrase was heard; a capture has begun.
    Woke,
    /// A capture ended with this audio. `last_speech` is when the voice detector last heard a voice.
    Turn {
        turn: Turn,
        samples: Vec<f32>,
        last_speech: Option<Instant>,
    },
}

struct Capture {
    endpoint: Endpointer,
    samples: Vec<f32>,
    pending: Vec<f32>,
    last_speech: Option<Instant>,
}

pub struct Pipeline {
    spotter: Box<dyn Spotter>,
    vad: Box<dyn Detector>,
    silence_secs: f32,
    max_secs: f32,
    capture: Option<Capture>,
    /// The last few seconds heard while idle, so a wake can hand over the audio just before it.
    recent: VecDeque<f32>,
}

/// More than the spotter's decision delay.
const RECENT_SECS: usize = 3;

impl Pipeline {
    pub fn new(
        spotter: Box<dyn Spotter>,
        vad: Box<dyn Detector>,
        silence_secs: f32,
        max_secs: f32,
    ) -> Self {
        Pipeline {
            spotter,
            vad,
            silence_secs,
            max_secs,
            capture: None,
            recent: VecDeque::new(),
        }
    }

    pub fn is_capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Start listening for a request now, with no wake word (the answer to a spoken question).
    pub fn begin_capture(&mut self) {
        self.vad.reset();
        self.capture = Some(Capture {
            endpoint: Endpointer::new(self.silence_secs, self.max_secs),
            samples: Vec::new(),
            pending: Vec::new(),
            last_speech: None,
        });
    }

    pub fn cancel_capture(&mut self) {
        self.capture = None;
    }

    /// Back to idle with a fresh spotter state, as at the start of a new recording.
    pub fn reset(&mut self) {
        self.capture = None;
        self.spotter.reset();
    }

    pub fn feed(&mut self, chunk: &[f32]) -> Option<Output> {
        let Some(cap) = self.capture.as_mut() else {
            self.recent.extend(chunk);
            let excess = self
                .recent
                .len()
                .saturating_sub(RECENT_SECS * SAMPLE_RATE as usize);
            self.recent.drain(..excess);
            let after = self.spotter.feed(chunk)?;
            self.begin_capture();
            // The request starts just before the phrase's first sound, which is already behind us.
            let keep = ((after * SAMPLE_RATE as f32) as usize).min(self.recent.len());
            let start = self.recent.len() - keep;
            let heard: Vec<f32> = self.recent.iter().skip(start).copied().collect();
            if let Some(cap) = self.capture.as_mut() {
                // Only the transcript gets the lead: the silence clock and the first-word wait
                // start now, at the chime, because the spotter decides about 0.5 s after the phrase.
                cap.samples.extend_from_slice(&heard);
            }
            self.recent.clear();
            return Some(Output::Woke);
        };
        cap.samples.extend_from_slice(chunk);
        cap.pending.extend_from_slice(chunk);
        let mut turn = Turn::Listening;
        while cap.pending.len() >= VAD_WINDOW && turn == Turn::Listening {
            let window: Vec<f32> = cap.pending.drain(..VAD_WINDOW).collect();
            let speech = self.vad.is_speech(&window);
            if speech {
                cap.last_speech = Some(Instant::now());
            }
            turn = cap
                .endpoint
                .push(VAD_WINDOW as f32 / SAMPLE_RATE as f32, speech);
        }
        if turn == Turn::Listening {
            return None;
        }
        let cap = self.capture.take()?;
        // The spotter has heard none of the capture; give it a fresh stream so the request's own
        // words cannot complete a keyword that began before the wake.
        self.spotter.reset();
        Some(Output::Turn {
            turn,
            samples: cap.samples,
            last_speech: cap.last_speech,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPEECH: f32 = 0.5;

    /// Wakes once `at` samples have been fed and takes back `lead` seconds.
    struct FakeSpotter {
        fed: usize,
        at: usize,
        lead: f32,
    }
    impl Spotter for FakeSpotter {
        fn feed(&mut self, samples: &[f32]) -> Option<f32> {
            let before = self.fed;
            self.fed += samples.len();
            (before < self.at && self.fed >= self.at).then_some(self.lead)
        }
        fn reset(&mut self) {}
    }

    /// Hears a voice where the test audio is loud.
    struct LoudIsSpeech;
    impl Detector for LoudIsSpeech {
        fn is_speech(&mut self, window: &[f32]) -> bool {
            window.iter().any(|s| s.abs() > 0.1)
        }
        fn reset(&mut self) {}
    }

    // Readings from a real clip, "First mate" then a 1.2 s pause then a spoken request, with 1 s of
    // lead-in: the real spotter woke when 33,600 samples were fed, took back 1.24 s, and the real
    // voice detector then read 39 silent windows, 46 voiced ones and silence again.
    fn clip(request: bool) -> Vec<f32> {
        let rate = SAMPLE_RATE as usize;
        let mut a = vec![0.0; rate]; // lead-in
        a.extend(vec![SPEECH; rate * 6 / 10]); // the phrase
        a.resize(33_600 + 39 * VAD_WINDOW, 0.0); // silence until the request
        if request {
            a.extend(vec![SPEECH; 46 * VAD_WINDOW]);
        }
        a.extend(vec![0.0; 6 * rate]);
        a
    }

    fn run(audio: &[f32]) -> Option<(Turn, Vec<f32>)> {
        let mut p = Pipeline::new(
            Box::new(FakeSpotter {
                fed: 0,
                at: 33_600,
                lead: 1.24,
            }),
            Box::new(LoudIsSpeech),
            0.8,
            30.0,
        );
        for chunk in audio.chunks(1600) {
            if let Some(Output::Turn { turn, samples, .. }) = p.feed(chunk) {
                return Some((turn, samples));
            }
        }
        None
    }

    // Intent: a user who waits for the chime still gets their request heard (the silence clock
    // starts at the wake, PRD VOI-3, docs/voice.md Use step 2). Missed before: no test reached Pipeline,
    // and the 40 replay clips have no pause after the phrase.
    #[test]
    fn a_request_spoken_after_a_pause_reaches_the_transcript_with_the_phrase() {
        let (turn, samples) = run(&clip(true)).expect("a turn ends");
        assert_eq!(turn, Turn::Ended);
        let request_end = 33_600 + 39 * VAD_WINDOW + 46 * VAD_WINDOW;
        assert!(samples.len() >= 19_840 + request_end - 33_600);
        let phrase_in = samples[..16_000].iter().any(|s| *s > 0.1);
        let request_in = samples[samples.len() - 20_000..].iter().any(|s| *s > 0.1);
        assert!(phrase_in && request_in);
    }

    // Intent: a wake followed only by silence sends nothing (docs/voice.md Use step 2).
    #[test]
    fn a_wake_followed_by_silence_ends_as_no_speech() {
        let (turn, _) = run(&clip(false)).expect("a turn ends");
        assert_eq!(turn, Turn::NoSpeech);
    }
}
