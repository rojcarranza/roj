//! The listening loop: wake, take a request, ask Claude Code, speak the answer.
use crate::answer::is_clear_yes;
use crate::audio::Mic;
use crate::claude::{Event, Session};
use crate::config::{Config, Paths};
use crate::endpoint::{Endpointer, Turn};
use crate::engines::{SAMPLE_RATE, Transcriber, VAD_WINDOW, Vad, WakeSpotter};
use crate::models;
use crate::speech::{Speaker, chime, take_sentences};
use crate::wakelog;
use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::mpsc;
use std::time::Duration;

enum Msg {
    Audio(Vec<f32>),
    Typed(String),
    Claude(Event),
}

#[derive(PartialEq)]
enum Purpose {
    Request,
    Permission,
}

struct Capture {
    purpose: Purpose,
    endpoint: Endpointer,
    samples: Vec<f32>,
    pending: Vec<f32>,
}

struct Pending {
    id: String,
    tool: String,
    summary: String,
}

pub fn run(config: &Config, paths: &Paths, headless: bool) -> Result<(), String> {
    let wake_dir = models::ensure(&paths.models_dir(), &models::WAKE)?;
    let vad_file = models::ensure(&paths.models_dir(), &models::VAD)?;
    let stt_dir = models::ensure(&paths.models_dir(), &models::STT)?;
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| e.to_string())?;
    let keywords = paths.data_dir().join("keywords.txt");
    let mut spotter = WakeSpotter::new(&wake_dir, &config.wake, &keywords)?;
    let mut vad = Vad::new(&vad_file)?;
    let transcriber = Transcriber::new(&stt_dir)?;
    std::fs::write(paths.pid_file(), std::process::id().to_string()).map_err(|e| e.to_string())?;

    let (tx, rx) = mpsc::channel::<Msg>();
    let (audio_tx, audio_rx) = mpsc::channel::<Vec<f32>>();
    let _mic = Mic::open(audio_tx)?;
    let t = tx.clone();
    std::thread::spawn(move || {
        while let Ok(chunk) = audio_rx.recv() {
            if t.send(Msg::Audio(chunk)).is_err() {
                break;
            }
        }
    });
    if !headless {
        let t = tx.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if t.send(Msg::Typed(line)).is_err() {
                    break;
                }
            }
        });
    }
    let (ev_tx, ev_rx) = mpsc::channel::<Event>();
    let t = tx;
    std::thread::spawn(move || {
        while let Ok(e) = ev_rx.recv() {
            if t.send(Msg::Claude(e)).is_err() {
                break;
            }
        }
    });
    let mut session = Session::start(&config.claude, &config.work_dir(&paths.home), ev_tx)
        .map_err(|e| format!("could not start {}: {e}", config.claude))?;
    let mut speaker = Speaker::new(config.voice.clone());
    let mut capture: Option<Capture> = None;
    let mut asks: VecDeque<Pending> = VecDeque::new();
    let mut asking: Option<Pending> = None;
    let mut text_buf = String::new();
    eprintln!(
        "roj-voice: listening for \"{}\"; type a line to talk in the terminal",
        config.wake.phrase
    );

    loop {
        speaker.pump();
        if capture.is_none()
            && asking.is_none()
            && !speaker.is_speaking()
            && let Some(p) = asks.pop_front()
        {
            speaker.say(&format!("May I use {}? Say yes or no.", p.summary));
            println!("[permission] {}", p.summary);
            asking = Some(p);
        }
        // The question is asked first; the answer is listened for once it has been spoken.
        if asking.is_some() && capture.is_none() && !speaker.is_speaking() {
            capture = Some(new_capture(Purpose::Permission, config));
            vad.reset();
        }
        if !session.is_alive() {
            return Err("Claude Code stopped".into());
        }
        let Ok(msg) = rx.recv_timeout(Duration::from_millis(100)) else {
            continue;
        };
        match msg {
            Msg::Audio(chunk) => {
                if let Some(cap) = capture.as_mut() {
                    cap.samples.extend_from_slice(&chunk);
                    cap.pending.extend_from_slice(&chunk);
                    let mut verdict = Turn::Listening;
                    while cap.pending.len() >= VAD_WINDOW && verdict == Turn::Listening {
                        let window: Vec<f32> = cap.pending.drain(..VAD_WINDOW).collect();
                        let speech = vad.is_speech(&window);
                        verdict = cap
                            .endpoint
                            .push(VAD_WINDOW as f32 / SAMPLE_RATE as f32, speech);
                    }
                    if verdict != Turn::Listening {
                        let Some(cap) = capture.take() else { continue };
                        let heard = if verdict == Turn::NoSpeech {
                            String::new()
                        } else {
                            transcriber.transcribe(&cap.samples)
                        };
                        finish_turn(&cap.purpose, &heard, &mut session, &mut asking)?;
                        if heard.is_empty() && cap.purpose == Purpose::Permission {
                            println!("[heard nothing, refused]");
                        }
                    }
                } else if spotter.feed(&chunk) > 0 {
                    speaker.stop();
                    if config.chime {
                        chime();
                    }
                    if let Err(e) = wakelog::append(&paths.wake_log(), config.wake.threshold) {
                        eprintln!("roj-voice: wake log: {e}");
                    }
                    vad.reset();
                    capture = Some(new_capture(Purpose::Request, config));
                }
            }
            Msg::Typed(line) => {
                let line = line.trim().to_string();
                if line.is_empty() {
                    continue;
                }
                if asking.is_some() {
                    capture = None;
                    finish_turn(&Purpose::Permission, &line, &mut session, &mut asking)?;
                } else {
                    session.ask(&line).map_err(|e| e.to_string())?;
                }
            }
            Msg::Claude(Event::Text(piece)) => {
                text_buf.push_str(&piece);
                let (sentences, rest) = take_sentences(&text_buf);
                for s in sentences {
                    println!("{s}");
                    speaker.say(&s);
                }
                text_buf = rest;
            }
            Msg::Claude(Event::Done) => {
                let rest = std::mem::take(&mut text_buf);
                if !rest.trim().is_empty() {
                    println!("{}", rest.trim());
                    speaker.say(&rest);
                }
            }
            Msg::Claude(Event::Permission { id, tool, summary }) => {
                asks.push_back(Pending { id, tool, summary })
            }
        }
    }
}

fn new_capture(purpose: Purpose, config: &Config) -> Capture {
    Capture {
        purpose,
        endpoint: Endpointer::new(config.silence_secs, config.max_request_secs),
        samples: Vec::new(),
        pending: Vec::new(),
    }
}

fn finish_turn(
    purpose: &Purpose,
    heard: &str,
    session: &mut Session,
    asking: &mut Option<Pending>,
) -> Result<(), String> {
    match purpose {
        Purpose::Request if !heard.is_empty() => {
            println!("> {heard}");
            session.ask(heard).map_err(|e| e.to_string())
        }
        Purpose::Request => Ok(()),
        Purpose::Permission => {
            if let Some(p) = asking.take() {
                let allow = is_clear_yes(heard);
                println!("[{} {}]", if allow { "allowed" } else { "refused" }, p.tool);
                session
                    .answer_permission(&p.id, allow)
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }
}
