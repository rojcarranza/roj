//! The three sherpa-onnx engines: wake word spotter, voice detector and speech to text.
use crate::config::Wake;
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OfflineRecognizer, OfflineRecognizerConfig, OnlineStream,
    VadModelConfig, VoiceActivityDetector,
};
use std::path::Path;

pub const SAMPLE_RATE: i32 = 16_000;
/// Window size the Silero detector reads at 16 kHz.
pub const VAD_WINDOW: usize = 512;

/// What the pipeline needs from a wake spotter, so its timing can be tested in memory.
pub trait Spotter {
    fn feed(&mut self, samples: &[f32]) -> Option<f32>;
    fn reset(&mut self);
}

/// What the pipeline needs from a voice detector.
pub trait Detector {
    fn is_speech(&mut self, window: &[f32]) -> bool;
    fn reset(&mut self);
}

impl Spotter for WakeSpotter {
    fn feed(&mut self, samples: &[f32]) -> Option<f32> {
        WakeSpotter::feed(self, samples)
    }
    fn reset(&mut self) {
        WakeSpotter::reset(self)
    }
}

impl Detector for Vad {
    fn is_speech(&mut self, window: &[f32]) -> bool {
        Vad::is_speech(self, window)
    }
    fn reset(&mut self) {
        Vad::reset(self)
    }
}

pub struct WakeSpotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
    /// Samples fed since the stream was last reset.
    fed: usize,
}

/// Audio kept from before the phrase's first sound.
const LEAD_SECS: f32 = 0.1;

impl WakeSpotter {
    /// `dir` holds the unpacked zh-en spotter; `keywords_file` is where the keyword line is written.
    pub fn new(dir: &Path, wake: &Wake, keywords_file: &Path) -> Result<Self, String> {
        std::fs::write(keywords_file, format!("{}\n", wake.keyword_line()?))
            .map_err(|e| e.to_string())?;
        let ep = "epoch-13-avg-2-chunk-16-left-64";
        let d = dir.display();
        let mut cfg = KeywordSpotterConfig::default();
        cfg.model_config.transducer.encoder = Some(format!("{d}/encoder-{ep}.int8.onnx"));
        cfg.model_config.transducer.decoder = Some(format!("{d}/decoder-{ep}.onnx"));
        cfg.model_config.transducer.joiner = Some(format!("{d}/joiner-{ep}.int8.onnx"));
        cfg.model_config.tokens = Some(format!("{d}/tokens.txt"));
        cfg.model_config.num_threads = 1;
        cfg.keywords_file = Some(keywords_file.display().to_string());
        let spotter =
            KeywordSpotter::create(&cfg).ok_or("could not start the wake word spotter")?;
        let stream = spotter.create_stream();
        Ok(WakeSpotter {
            spotter,
            stream,
            fed: 0,
        })
    }

    /// Feed audio. On a wake, returns how many seconds of audio to take back from the phrase's start:
    /// the spotter decides well after the last sound, so the request has already begun by then.
    pub fn feed(&mut self, samples: &[f32]) -> Option<f32> {
        self.stream.accept_waveform(SAMPLE_RATE, samples);
        self.fed += samples.len();
        let mut woke = None;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            if let Some(res) = self.spotter.get_result(&self.stream)
                && !res.keyword.is_empty()
            {
                // Timestamps count from the start of the current stream, as `fed` does. The
                // request is taken from just before the phrase's first sound: the spotter's
                // end-of-phrase times are too uncertain to cut at without losing the first
                // words, so the phrase travels with the request and Claude is told to ignore it.
                let start = (res.timestamps.first().copied().unwrap_or(0.0) - LEAD_SECS).max(0.0);
                woke = Some((self.fed as f32 / SAMPLE_RATE as f32 - start).max(0.0));
                self.restart();
            }
        }
        woke
    }

    pub fn reset(&mut self) {
        self.restart();
    }

    /// A new stream, not `reset` on the old one: that keeps audio fed but not yet decoded, and
    /// then `fed` and the spotter's timestamps would count from different points.
    fn restart(&mut self) {
        self.stream = self.spotter.create_stream();
        self.fed = 0;
    }
}

pub struct Vad {
    detector: VoiceActivityDetector,
}

impl Vad {
    pub fn new(model: &Path) -> Result<Self, String> {
        let mut cfg = VadModelConfig::default();
        cfg.silero_vad.model = Some(model.display().to_string());
        cfg.silero_vad.threshold = 0.5;
        // The endpointer owns the silence rule; Silero's own hold-over would add to it.
        cfg.silero_vad.min_silence_duration = 0.032;
        cfg.silero_vad.min_speech_duration = 0.1;
        cfg.silero_vad.window_size = VAD_WINDOW as i32;
        cfg.sample_rate = SAMPLE_RATE;
        let detector = VoiceActivityDetector::create(&cfg, 30.0)
            .ok_or("could not start the voice detector")?;
        Ok(Vad { detector })
    }

    /// Whether a voice is heard in this window.
    pub fn is_speech(&mut self, window: &[f32]) -> bool {
        self.detector.accept_waveform(window);
        let speech = self.detector.detected();
        while !self.detector.is_empty() {
            self.detector.pop();
        }
        speech
    }

    pub fn reset(&mut self) {
        self.detector.reset();
    }
}

pub struct Transcriber {
    recognizer: OfflineRecognizer,
}

impl Transcriber {
    pub fn new(dir: &Path) -> Result<Self, String> {
        let d = dir.display();
        let mut cfg = OfflineRecognizerConfig::default();
        cfg.model_config.transducer.encoder = Some(format!("{d}/encoder.int8.onnx"));
        cfg.model_config.transducer.decoder = Some(format!("{d}/decoder.int8.onnx"));
        cfg.model_config.transducer.joiner = Some(format!("{d}/joiner.int8.onnx"));
        cfg.model_config.tokens = Some(format!("{d}/tokens.txt"));
        cfg.model_config.model_type = Some("nemo_transducer".into());
        cfg.model_config.num_threads = 2;
        let recognizer = OfflineRecognizer::create(&cfg).ok_or("could not start speech to text")?;
        Ok(Transcriber { recognizer })
    }

    pub fn transcribe(&self, samples: &[f32]) -> String {
        let stream = self.recognizer.create_stream();
        stream.accept_waveform(SAMPLE_RATE, samples);
        self.recognizer.decode(&stream);
        stream
            .get_result()
            .map(|r| r.text.trim().to_string())
            .unwrap_or_default()
    }
}
