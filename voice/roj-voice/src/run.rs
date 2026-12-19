//! The listening loop: wake, take a request, ask Claude Code, speak the answer.
use crate::answer::is_clear_yes;
use crate::audio::Mic;
use crate::claude::{Event, Session};
use crate::config::{Config, Paths};
use crate::endpoint::Turn;
use crate::engines::{Transcriber, Vad, WakeSpotter};
use crate::pipeline::{Output, Pipeline};
use crate::speech::{Speaker, chime, take_sentences};
use crate::{models, service, wakelog};
use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::mpsc;
use std::time::{Duration, Instant};

enum Msg {
    Audio(Vec<f32>),
    Typed(String),
    Claude(Event),
}

struct Pending {
    id: String,
    tool: String,
    summary: String,
    input: String,
}

/// What a capture is for.
#[derive(PartialEq, Clone, Copy)]
enum Purpose {
    Request,
    Permission,
}

const COULD_NOT_ANSWER: &str = "Claude Code could not answer.";

pub fn run(config: &Config, paths: &Paths, headless: bool) -> Result<(), String> {
    if let Ok(pid) = std::fs::read_to_string(paths.pid_file()) {
        let pid = pid.trim();
        if pid != std::process::id().to_string() && service::is_ours(pid) {
            return Err(format!(
                "roj-voice is already listening (process {pid}); run `roj-voice stop` first"
            ));
        }
    }
    let wake_dir = models::ensure(&paths.models_dir(), &models::WAKE)?;
    let vad_file = models::ensure(&paths.models_dir(), &models::VAD)?;
    let stt_dir = models::ensure(&paths.models_dir(), &models::STT)?;
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| e.to_string())?;
    let spotter = WakeSpotter::new(
        &wake_dir,
        &config.wake,
        &paths.data_dir().join("keywords.txt"),
    )?;
    let mut pipeline = Pipeline::new(
        spotter,
        Vad::new(&vad_file)?,
        config.silence_secs,
        config.max_request_secs,
    );
    let transcriber = Transcriber::new(&stt_dir)?;
    std::fs::write(paths.pid_file(), std::process::id().to_string()).map_err(|e| e.to_string())?;

    let (tx, rx) = mpsc::channel::<Msg>();
    let (audio_tx, audio_rx) = mpsc::channel::<Vec<f32>>();
    let _mic = Mic::open(audio_tx)?;
    forward(audio_rx, &tx, Msg::Audio);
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
    forward(ev_rx, &tx, Msg::Claude);
    let mut session = Session::start(&config.claude, &config.work_dir(&paths.home), ev_tx)
        .map_err(|e| format!("could not start {}: {e}", config.claude))?;
    let mut speaker = Speaker::new(config.voice.clone());

    let mut purpose = Purpose::Request;
    let mut asks: VecDeque<Pending> = VecDeque::new();
    let mut asking: Option<Pending> = None;
    let mut text_buf = String::new();
    // Turns sent to Claude Code whose result has not arrived, and how many of the oldest to
    // keep silent because the user interrupted them with the wake word.
    let mut open_turns = 0_usize;
    let mut silenced_turns = 0_usize;
    // From the end of the user's speech to the first sentence handed to the voice.
    let mut speech_ended: Option<Instant> = None;
    eprintln!(
        "roj-voice: listening for \"{}\"; type a line to talk in the terminal",
        config.wake.phrase
    );

    loop {
        speaker.pump();
        if !pipeline.is_capturing()
            && asking.is_none()
            && !speaker.is_speaking()
            && let Some(p) = asks.pop_front()
        {
            speaker.say(&format!("May I use {}? Say yes or no.", p.summary));
            println!("[permission] {}: {}", p.tool, p.input);
            asking = Some(p);
        }
        // The question is spoken first; the answer is listened for once it has finished.
        if asking.is_some() && !pipeline.is_capturing() && !speaker.is_speaking() {
            purpose = Purpose::Permission;
            pipeline.begin_capture();
        }
        if !session.is_alive() {
            speak_and_wait(&mut speaker, COULD_NOT_ANSWER);
            return Err("Claude Code stopped".into());
        }
        let Ok(msg) = rx.recv_timeout(Duration::from_millis(100)) else {
            continue;
        };
        match msg {
            Msg::Audio(chunk) => match pipeline.feed(&chunk) {
                Some(Output::Woke) => {
                    // The wake word stops the speech and the rest of that answer.
                    speaker.stop();
                    text_buf.clear();
                    silenced_turns = open_turns;
                    purpose = Purpose::Request;
                    if config.chime {
                        chime();
                    }
                    if let Err(e) = wakelog::append(&paths.wake_log(), config.wake.threshold) {
                        eprintln!("roj-voice: wake log: {e}");
                    }
                }
                Some(Output::Turn {
                    turn,
                    samples,
                    last_speech,
                }) => {
                    let heard = if turn == Turn::NoSpeech {
                        String::new()
                    } else {
                        transcriber.transcribe(&samples)
                    };
                    if purpose == Purpose::Request && !heard.is_empty() {
                        speech_ended = last_speech;
                    }
                    answer(purpose, &heard, &mut session, &mut asking, &mut open_turns)?;
                }
                None => {}
            },
            Msg::Typed(line) => {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if asking.is_some() {
                    pipeline.cancel_capture();
                    answer(
                        Purpose::Permission,
                        line,
                        &mut session,
                        &mut asking,
                        &mut open_turns,
                    )?;
                } else {
                    session.ask(line).map_err(|e| e.to_string())?;
                    open_turns += 1;
                }
            }
            Msg::Claude(Event::Text(piece)) => {
                if silenced_turns > 0 {
                    continue;
                }
                text_buf.push_str(&piece);
                let (sentences, rest) = take_sentences(&text_buf);
                for s in sentences {
                    say(&mut speaker, &s, pipeline.is_capturing(), &mut speech_ended);
                }
                text_buf = rest;
            }
            Msg::Claude(Event::Done { is_error }) => {
                open_turns = open_turns.saturating_sub(1);
                if silenced_turns > 0 {
                    silenced_turns -= 1;
                    continue;
                }
                let rest = std::mem::take(&mut text_buf);
                if is_error {
                    say(&mut speaker, COULD_NOT_ANSWER, false, &mut speech_ended);
                } else if !rest.trim().is_empty() {
                    say(
                        &mut speaker,
                        &rest,
                        pipeline.is_capturing(),
                        &mut speech_ended,
                    );
                }
            }
            Msg::Claude(Event::Permission {
                id,
                tool,
                summary,
                input,
            }) => asks.push_back(Pending {
                id,
                tool,
                summary,
                input,
            }),
        }
    }
}

fn forward<T: Send + 'static, U: Send + 'static>(
    from: mpsc::Receiver<T>,
    to: &mpsc::Sender<U>,
    wrap: fn(T) -> U,
) {
    let to = to.clone();
    std::thread::spawn(move || {
        while let Ok(item) = from.recv() {
            if to.send(wrap(item)).is_err() {
                break;
            }
        }
    });
}

/// Print a sentence and, unless a capture is open (the voice would land in the user's request), speak it.
fn say(speaker: &mut Speaker, sentence: &str, capturing: bool, speech_ended: &mut Option<Instant>) {
    println!("{}", sentence.trim());
    if capturing {
        return;
    }
    if let Some(t) = speech_ended.take() {
        println!(
            "[first spoken sentence {:.2} s after the end of speech]",
            t.elapsed().as_secs_f32()
        );
    }
    speaker.say(sentence);
}

fn speak_and_wait(speaker: &mut Speaker, text: &str) {
    speaker.say(text);
    let until = Instant::now() + Duration::from_secs(5);
    while speaker.is_speaking() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn answer(
    purpose: Purpose,
    heard: &str,
    session: &mut Session,
    asking: &mut Option<Pending>,
    open_turns: &mut usize,
) -> Result<(), String> {
    match purpose {
        Purpose::Request if !heard.is_empty() => {
            println!("> {heard}");
            session.ask(heard).map_err(|e| e.to_string())?;
            *open_turns += 1;
        }
        Purpose::Request => {}
        Purpose::Permission => {
            if let Some(p) = asking.take() {
                let allow = is_clear_yes(heard);
                println!("[{} {}]", if allow { "allowed" } else { "refused" }, p.tool);
                session
                    .answer_permission(&p.id, allow)
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
