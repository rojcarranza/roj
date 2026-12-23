//! The default microphone as 16 kHz mono f32 chunks. No audio is written anywhere.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::Sender;

/// Turns device chunks (interleaved, any rate) into 16 kHz mono. Each output sample is the mean of
/// the input over its own 1/16000 s window. That weakens sound above 8 kHz (a third of a 12 kHz
/// tone at 48 kHz) but does not remove it, and what remains still folds into the speech band. The unused tail of a chunk is kept so the next chunk continues without a
/// click.
pub struct Resampler {
    channels: usize,
    step: f64,
    mono: Vec<f32>,
    pos: f64,
}

impl Resampler {
    pub fn new(channels: usize, rate: u32) -> Resampler {
        Resampler {
            channels,
            step: f64::from(rate) / 16_000.0,
            mono: Vec::new(),
            pos: 0.0,
        }
    }

    pub fn process(&mut self, data: &[f32]) -> Vec<f32> {
        let ch = self.channels;
        self.mono
            .extend(data.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
        let mut out = Vec::new();
        while self.pos + self.step <= self.mono.len() as f64 {
            let (start, end) = (self.pos, self.pos + self.step);
            let mut sum = 0.0_f64;
            let first = start as usize;
            for (i, v) in self.mono[first..end.ceil() as usize].iter().enumerate() {
                let i = first + i;
                let overlap = end.min((i + 1) as f64) - start.max(i as f64);
                sum += f64::from(*v) * overlap;
            }
            out.push((sum / self.step) as f32);
            self.pos = end;
        }
        let used = self.pos as usize;
        self.mono.drain(..used);
        self.pos -= used as f64;
        out
    }
}

pub struct Mic {
    _stream: cpal::Stream,
}

impl Mic {
    pub fn open(tx: Sender<Vec<f32>>) -> Result<Mic, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone found, or the microphone permission was refused")?;
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        let channels = usize::from(config.channels());
        let rate = config.sample_rate();
        let mut resampler = Resampler::new(channels, rate);
        let stream = device
            .build_input_stream(
                config.config(),
                move |data: &[f32], _| {
                    let _ = tx.send(resampler.process(data));
                },
                |e| eprintln!("roj-voice: microphone error: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Mic { _stream: stream })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f64, rate: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * freq * i as f64 / rate).sin() as f32)
            .collect()
    }

    // Intent: the microphone is read as 16 kHz mono whatever the device gives (architecture chapter 12).
    #[test]
    fn stereo_48k_becomes_mono_16k_with_a_third_of_the_samples() {
        let stereo: Vec<f32> = (0..960).flat_map(|i| [i as f32, i as f32 + 2.0]).collect();
        let out = Resampler::new(2, 48_000).process(&stereo);
        assert_eq!(out.len(), 320);
        assert!((out[0] - 2.0).abs() < 1e-4); // mean of mono 1, 2, 3
        assert!((out[1] - 5.0).abs() < 1e-4); // mean of mono 4, 5, 6
    }

    #[test]
    fn a_16k_mono_device_passes_through_unchanged() {
        assert_eq!(Resampler::new(1, 16_000).process(&[0.5, -0.5]), [0.5, -0.5]);
    }

    // Intent: live wake accuracy matches replay (review V9): sound above 8 kHz must not fold into the speech band, which linear interpolation without a filter did at full strength.
    #[test]
    fn a_12k_tone_does_not_fold_into_the_speech_band_at_full_strength() {
        let out = Resampler::new(1, 48_000).process(&tone(12_000.0, 48_000.0, 4_800));
        let peak = out.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(peak < 0.4, "{peak}");
    }

    // Intent: callback-sized chunks give the same audio as one block, with no click at a chunk edge (review V9, the old negative carry).
    #[test]
    fn chunk_edges_do_not_change_the_audio() {
        let input = tone(440.0, 44_100.0, 4_410);
        let whole = Resampler::new(1, 44_100).process(&input);
        let mut r = Resampler::new(1, 44_100);
        let chunked: Vec<f32> = input.chunks(97).flat_map(|c| r.process(c)).collect();
        assert!(chunked.len() + 1 >= whole.len() && chunked.len() <= whole.len());
        for (a, b) in whole.iter().zip(&chunked) {
            assert!((a - b).abs() < 1e-5);
        }
    }
}
