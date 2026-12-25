//! The listening loop: wake, take a request, ask Claude Code, speak the answer.
use crate::answer::is_clear_yes;
use crate::audio::Mic;
use crate::claude::{self, Event, Session};
use crate::config::{Config, Paths};
use crate::endpoint::Turn;
use crate::engines::{Transcriber, Vad, WakeSpotter};
use crate::pipeline::{Output, Pipeline};
use crate::speech::{Speaker, chime, take_sentences};
use crate::turns::Turns;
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
    /// A yes for this tool is taken from the keyboard only, never from speech.
    typed_only: bool,
}

/// What a capture is for.
#[derive(PartialEq, Clone, Copy)]
enum Purpose {
    Request,
    Permission,
}

/// How a permission ask is answered.
#[derive(Debug, PartialEq)]
enum AskRoute {
    /// Open a capture for a spoken yes or no.
    Listen,
    /// Wait for a yes typed in the terminal; speech cannot allow this tool.
    WaitForTyping,
    /// Nobody can type (login item), so refuse at once.
    Refuse,
}

fn ask_route(tool: &str, input: &str, headless: bool) -> AskRoute {
    match (claude::spoken_yes_allowed(tool, input), headless) {
        (true, _) => AskRoute::Listen,
        (false, true) => AskRoute::Refuse,
        (false, false) => AskRoute::WaitForTyping,
    }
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
        Box::new(spotter),
        Box::new(Vad::new(&vad_file)?),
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
    let mut turns = Turns::default();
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
            println!("[permission] {}: {}", p.tool, p.input);
            let route = ask_route(&p.tool, &p.input, headless);
            if route == AskRoute::Listen {
                speaker.say(&format!("May I use {}? Say yes or no.", p.summary));
                asking = Some(p);
            } else if route == AskRoute::Refuse {
                println!("[refused {}]", p.tool);
                speaker.say(&format!(
                    "I refused {}: it needs a typed yes and nobody can type here.",
                    p.summary
                ));
                session
                    .answer_permission(&p.id, claude::Answer::NeedsTyping)
                    .map_err(|e| e.to_string())?;
            } else {
                speaker.say(&format!(
                    "May I use {}? Type yes in the terminal; speech cannot allow it.",
                    p.summary
                ));
                asking = Some(p);
            }
        }
        // The question is spoken first; the answer is listened for once it has finished.
        if asking.as_ref().is_some_and(|p| !p.typed_only)
            && !pipeline.is_capturing()
            && !speaker.is_speaking()
        {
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
                    turns.interrupted();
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
                    answer(purpose, &heard, &mut session, &mut asking, &mut turns)?;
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
                        &mut turns,
                    )?;
                } else {
                    session.ask(line).map_err(|e| e.to_string())?;
                    turns.asked();
                }
            }
            Msg::Claude(Event::Text(piece)) => {
                turns.answering();
                if !turns.may_speak() {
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
                if !turns.finished() {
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
            }) => {
                turns.answering();
                asks.push_back(Pending {
                    id,
                    typed_only: !claude::spoken_yes_allowed(&tool, &input),
                    tool,
                    summary,
                    input,
                });
            }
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
    turns: &mut Turns,
) -> Result<(), String> {
    match purpose {
        Purpose::Request if !heard.is_empty() => {
            println!("> {heard}");
            session.ask(heard).map_err(|e| e.to_string())?;
            turns.asked();
        }
        Purpose::Request => {}
        Purpose::Permission => {
            if let Some(p) = asking.take() {
                let allow = is_clear_yes(heard);
                println!("[{} {}]", if allow { "allowed" } else { "refused" }, p.tool);
                session
                    .answer_permission(&p.id, claude::Answer::from_yes(allow))
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: a spoken yes is taken only for file tools; any other tool waits for typing, or is refused where nobody can type (docs/voice.md, Use step 4).
    #[test]
    fn an_ask_listens_only_for_file_tools_and_otherwise_waits_for_typing_or_refuses() {
        const F: &str = r#"{"file_path":"/Users/x/a.md"}"#;
        assert_eq!(ask_route("Edit", F, false), AskRoute::Listen);
        assert_eq!(
            ask_route("Edit", r#"{"file_path":"/Users/x/.zshrc"}"#, true),
            AskRoute::Refuse
        );
        assert_eq!(ask_route("Edit", F, true), AskRoute::Listen);
        assert_eq!(ask_route("Bash", F, false), AskRoute::WaitForTyping);
        assert_eq!(ask_route("Bash", F, true), AskRoute::Refuse);
    }

    // Intent: the listener takes no step toward the first mate without a typed yes, so the wake phrase alone sends nothing (docs/models/FirstMate.tla, GATE).
    #[test]
    fn every_call_toward_the_first_mate_needs_typing_and_is_refused_where_nobody_can() {
        for (tool, input) in [
            (
                "Skill",
                r#"{"skill":"firstmate","args":"ship the footer fix today"}"#,
            ),
            ("Skill", r#"{"skill":"firstmate"}"#),
            (
                "Bash",
                r#"{"command":"infinitary-axi say --wait \"ship the footer fix today\""}"#,
            ),
            ("Bash", r#"{"command":"roj handoff check"}"#),
            (
                "Bash",
                r#"{"command":"roj handoff begin --need x --kind other"}"#,
            ),
            ("Bash", r#"{"command":"infinitary-axi"}"#),
        ] {
            assert_eq!(
                ask_route(tool, input, true),
                AskRoute::Refuse,
                "{tool} {input}"
            );
            assert_eq!(
                ask_route(tool, input, false),
                AskRoute::WaitForTyping,
                "{tool} {input}"
            );
        }
    }
}
