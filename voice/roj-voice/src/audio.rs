//! The default microphone as 16 kHz mono f32 chunks. No audio is written anywhere.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::mpsc::Sender;

/// Average interleaved channels to mono and resample to 16 kHz by linear interpolation.
pub fn to_16k_mono(data: &[f32], channels: usize, rate: u32, carry: &mut f64) -> Vec<f32> {
    let mono: Vec<f32> = data
        .chunks(channels)
        .map(|f| f.iter().sum::<f32>() / channels as f32)
        .collect();
    if rate == 16_000 {
        return mono;
    }
    let step = f64::from(rate) / 16_000.0;
    let mut out = Vec::new();
    let mut pos = *carry;
    while (pos as usize) + 1 < mono.len() {
        let i = pos as usize;
        let frac = (pos - i as f64) as f32;
        out.push(mono[i] * (1.0 - frac) + mono[i + 1] * frac);
        pos += step;
    }
    *carry = pos - mono.len() as f64;
    out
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
        let mut carry = 0.0_f64;
        let stream = device
            .build_input_stream(
                config.config(),
                move |data: &[f32], _| {
                    let _ = tx.send(to_16k_mono(data, channels, rate, &mut carry));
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

    // Intent: the microphone is read as 16 kHz mono whatever the device gives (PRD VOI-2, docs/voice.md).
    #[test]
    fn stereo_48k_becomes_mono_16k_with_a_third_of_the_samples() {
        let stereo: Vec<f32> = (0..960).flat_map(|i| [i as f32, i as f32 + 2.0]).collect();
        let mut carry = 0.0;
        let out = to_16k_mono(&stereo, 2, 48_000, &mut carry);
        assert!((319..=320).contains(&out.len()), "{}", out.len());
        assert!((out[0] - 1.0).abs() < 1e-6); // mean of 0 and 2
        assert!((out[1] - 4.0).abs() < 1e-4); // input sample 3, mean of 3 and 5
    }

    #[test]
    fn a_16k_mono_device_passes_through_unchanged() {
        let mut carry = 0.0;
        assert_eq!(
            to_16k_mono(&[0.5, -0.5], 1, 16_000, &mut carry),
            [0.5, -0.5]
        );
    }
}
