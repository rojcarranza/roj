//! roj-voice: a hands-free voice listener for Roj on a Mac. It links no roj crate and starts
//! the user's own Claude Code; `roj` itself starts no model.
mod answer;
mod audio;
mod claude;
mod config;
mod endpoint;
mod engines;
mod models;
mod pipeline;
mod run;
mod service;
mod speech;
mod turns;
mod wakelog;

use clap::{Parser, Subcommand};
use config::{Config, Paths};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about = "Hands-free voice listener for Roj")]
struct Cli {
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Listen for the wake word (the default).
    Run {
        /// No terminal chat; used by the login item.
        #[arg(long)]
        headless: bool,
    },
    /// Start at every login.
    Install,
    /// Stop the listener and remove the login item.
    Stop,
    /// Run the wake spotter over 16 kHz mono WAV files and print one JSON line each.
    Replay {
        files: Vec<PathBuf>,
        /// Also print what speech to text hears.
        #[arg(long)]
        transcribe: bool,
    },
}

fn main() -> ExitCode {
    match go(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("roj-voice: {e}");
            ExitCode::FAILURE
        }
    }
}

fn go(cli: Cli) -> Result<(), String> {
    let paths = Paths::from_env()?;
    match cli.command.unwrap_or(Cmd::Run { headless: false }) {
        Cmd::Run { headless } => run::run(&Config::load(&paths.config_file())?, &paths, headless),
        Cmd::Install => {
            service::install(&paths).map(|()| println!("roj-voice will start at login"))
        }
        Cmd::Stop => service::stop(&paths).map(|said| println!("{said}")),
        Cmd::Replay { files, transcribe } => replay(
            &Config::load(&paths.config_file())?,
            &paths,
            &files,
            transcribe,
        ),
    }
}

/// Replay files through the listener's own wake, capture, end-of-turn and speech-to-text path,
/// in the 100 ms chunks the microphone delivers, then print one JSON line per file.
fn replay(
    config: &Config,
    paths: &Paths,
    files: &[PathBuf],
    transcribe: bool,
) -> Result<(), String> {
    let wake_dir = models::ensure(&paths.models_dir(), &models::WAKE)?;
    let vad_file = models::ensure(&paths.models_dir(), &models::VAD)?;
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| e.to_string())?;
    let spotter = engines::WakeSpotter::new(
        &wake_dir,
        &config.wake,
        &paths.data_dir().join("keywords-replay.txt"),
    )?;
    let mut pipeline = pipeline::Pipeline::new(
        Box::new(spotter),
        Box::new(engines::Vad::new(&vad_file)?),
        config.silence_secs,
        config.max_request_secs,
    );
    let stt = if transcribe {
        Some(engines::Transcriber::new(&models::ensure(
            &paths.models_dir(),
            &models::STT,
        )?)?)
    } else {
        None
    };
    // Long enough to end a capture left open at the end of a file.
    let tail = vec![0.0_f32; 16_000 * 6];
    for file in files {
        // Each file starts on a fresh spotter stream so results do not depend on file order.
        pipeline.reset();
        let samples = read_wav(file)?;
        let (mut wakes, mut texts) = (0, Vec::new());
        for chunk in samples.chunks(1600).chain(tail.chunks(1600)) {
            match pipeline.feed(chunk) {
                Some(pipeline::Output::Woke) => wakes += 1,
                Some(pipeline::Output::Turn { turn, samples, .. }) => {
                    if let Some(s) = &stt {
                        let text = if turn == endpoint::Turn::NoSpeech {
                            String::new()
                        } else {
                            s.transcribe(&samples)
                        };
                        texts.push(text);
                    }
                }
                None => {}
            }
        }
        println!(
            "{}",
            serde_json::json!({"file": file, "wakes": wakes, "text": texts.first()})
        );
    }
    Ok(())
}

fn read_wav(path: &PathBuf) -> Result<Vec<f32>, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = r.spec();
    if spec.sample_rate != 16_000 || spec.channels != 1 || spec.bits_per_sample != 16 {
        return Err(format!("{}: need 16 kHz mono 16-bit WAV", path.display()));
    }
    r.samples::<i16>()
        .map(|s| s.map(|v| f32::from(v) / 32768.0).map_err(|e| e.to_string()))
        .collect()
}
