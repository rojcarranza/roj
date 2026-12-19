//! Wake, capture, end of turn: the one path both the listener and `replay` take, so a replayed
//! clip reaches speech to text exactly as live audio does: the request is the audio from just
//! before the wake phrase's first sound, so the phrase itself travels with it. The endpointer hears only what follows the wake.
use crate::endpoint::{Endpointer, Turn};
use crate::engines::{SAMPLE_RATE, VAD_WINDOW, Vad, WakeSpotter};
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
    spotter: WakeSpotter,
    vad: Vad,
    silence_secs: f32,
    max_secs: f32,
    capture: Option<Capture>,
    /// The last few seconds heard while idle, so a wake can hand over the audio just before it.
    recent: VecDeque<f32>,
}

/// More than the spotter's decision delay.
const RECENT_SECS: usize = 3;

impl Pipeline {
    pub fn new(spotter: WakeSpotter, vad: Vad, silence_secs: f32, max_secs: f32) -> Self {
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
