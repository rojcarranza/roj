//! How a result looks on this machine: which format a run gets, whether it has colour, how
//! wide the lines may be, and how the core's styled lines are drawn. The core builds the
//! lines; every decision about the terminal is made here.

use anstyle::{AnsiColor, Effects, Style as Ansi};
use roj_core::{Color, DEFAULT_WIDTH, Format, Line, Style, plain};
use std::fmt::Write as _;

/// A way to read the environment, so the rules below are tested without touching it.
pub(crate) type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Set by the agents roj knows; a run under one gets agent lines even in a real terminal.
const AGENT_MARKERS: [&str; 6] = [
    "AGENT",
    "AI_AGENT",
    "CLAUDECODE",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "CODEX_SANDBOX",
];

/// Narrower than this and a row cannot hold a name and a word of prose.
const NARROWEST: usize = 20;

fn set(env: Env, name: &str) -> bool {
    env(name).is_some_and(|v| !v.is_empty())
}

/// The one rule for the output format. First what the person asked for: `--agent`, then
/// `--format` or `ROJ_FORMAT`. Then the surroundings: standard output that is not a terminal
/// gives agent lines, and so does a known agent marker in the environment. Otherwise text.
pub(crate) fn pick_format(
    agent: bool,
    flag: Option<&str>,
    stdout_is_terminal: bool,
    env: Env,
) -> Format {
    if agent {
        return Format::Agent;
    }
    match flag {
        Some("json") => return Format::Json,
        Some("agent") => return Format::Agent,
        Some("text") => return Format::Text,
        _ => {}
    }
    if !stdout_is_terminal || AGENT_MARKERS.iter().any(|m| set(env, m)) {
        Format::Agent
    } else {
        Format::Text
    }
}

/// Colour only where a person reads it. `NO_COLOR`, `--no-color` and `TERM=dumb` turn it off
/// and win over `CLICOLOR_FORCE=1`, which turns it on away from a terminal.
pub(crate) fn use_color(stream_is_terminal: bool, no_color_flag: bool, env: Env) -> bool {
    if no_color_flag || set(env, "NO_COLOR") || env("TERM").as_deref() == Some("dumb") {
        return false;
    }
    if env("CLICOLOR_FORCE").is_some_and(|v| !v.is_empty() && v != "0") {
        return true;
    }
    stream_is_terminal
}

/// `ROJ_WIDTH` for tests, else the terminal's width, else 80.
pub(crate) fn width(env: Env, terminal: Option<usize>) -> usize {
    env("ROJ_WIDTH")
        .and_then(|w| w.trim().parse::<usize>().ok())
        .or(terminal)
        .unwrap_or(DEFAULT_WIDTH)
        .max(NARROWEST)
}

pub(crate) fn terminal_width() -> Option<usize> {
    terminal_size::terminal_size().map(|(w, _)| usize::from(w.0))
}

fn ansi(style: Style) -> Ansi {
    let mut s = Ansi::new();
    if style.bold {
        s = s.effects(Effects::BOLD);
    }
    if style.dim {
        s = s.effects(s.get_effects() | Effects::DIMMED);
    }
    let color = style.color.map(|c| match c {
        Color::Cyan => AnsiColor::Cyan,
        Color::Green => AnsiColor::Green,
        Color::Yellow => AnsiColor::Yellow,
        Color::Red => AnsiColor::Red,
    });
    s.fg_color(color.map(Into::into))
}

/// The lines as text, each ending in a newline, with escape codes when `color` is on.
/// Spaces at the end of a line are dropped so a padded last column leaves no trailing blanks.
pub(crate) fn paint(lines: &[Line], color: bool) -> String {
    if !color {
        return plain(lines);
    }
    let mut out = String::new();
    for line in lines {
        let mut spans: Vec<(String, Style)> =
            line.iter().map(|s| (s.text.clone(), s.style)).collect();
        while let Some((text, _)) = spans.last_mut() {
            text.truncate(text.trim_end_matches(' ').len());
            if text.is_empty() {
                spans.pop();
            } else {
                break;
            }
        }
        for (text, style) in spans {
            if style == Style::PLAIN {
                out.push_str(&text);
            } else {
                let s = ansi(style);
                let _ = write!(out, "{s}{text}{s:#}");
            }
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    //! Intent: the format rule, colour switches and width rule the plan sets (card on the
    //! terminal text view). Layer: unit, because each rule is a pure function of its inputs.
    use super::*;
    use roj_core::Span;

    fn none(_: &str) -> Option<String> {
        None
    }

    fn with(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| owned.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    }

    #[test]
    fn a_terminal_with_no_marker_and_no_flag_gets_text() {
        assert_eq!(pick_format(false, None, true, &none), Format::Text);
    }

    #[test]
    fn a_pipe_gets_agent_lines() {
        assert_eq!(pick_format(false, None, false, &none), Format::Agent);
    }

    #[test]
    fn every_agent_marker_gives_agent_lines_in_a_terminal() {
        for marker in AGENT_MARKERS {
            let env = with(&[(marker, "1")]);
            assert_eq!(
                pick_format(false, None, true, &env),
                Format::Agent,
                "{marker}"
            );
        }
    }

    #[test]
    fn an_empty_marker_is_not_a_marker() {
        let env = with(&[("CLAUDECODE", "")]);
        assert_eq!(pick_format(false, None, true, &env), Format::Text);
    }

    #[test]
    fn the_flags_win_over_the_terminal_and_the_markers() {
        let env = with(&[("CLAUDECODE", "1")]);
        assert_eq!(pick_format(false, Some("text"), false, &env), Format::Text);
        assert_eq!(pick_format(false, Some("json"), true, &none), Format::Json);
        assert_eq!(pick_format(true, Some("text"), true, &none), Format::Agent);
    }

    #[test]
    fn colour_follows_the_terminal_and_the_three_switches_turn_it_off() {
        assert!(use_color(true, false, &none));
        assert!(!use_color(false, false, &none));
        assert!(!use_color(true, true, &none));
        assert!(!use_color(true, false, &with(&[("NO_COLOR", "1")])));
        assert!(!use_color(true, false, &with(&[("TERM", "dumb")])));
        // The convention: an empty NO_COLOR does not count.
        assert!(use_color(true, false, &with(&[("NO_COLOR", "")])));
    }

    #[test]
    fn clicolor_force_turns_colour_on_off_a_terminal_but_not_over_no_color() {
        let force = with(&[("CLICOLOR_FORCE", "1")]);
        assert!(use_color(false, false, &force));
        let both = with(&[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")]);
        assert!(!use_color(false, false, &both));
        assert!(!use_color(false, false, &with(&[("CLICOLOR_FORCE", "0")])));
    }

    #[test]
    fn width_is_roj_width_then_the_terminal_then_eighty() {
        assert_eq!(width(&with(&[("ROJ_WIDTH", "60")]), Some(120)), 60);
        assert_eq!(width(&none, Some(120)), 120);
        assert_eq!(width(&none, None), 80);
        assert_eq!(width(&with(&[("ROJ_WIDTH", "wide")]), None), 80);
        // A row cannot hold a name and a word of prose in less than 20 columns.
        assert_eq!(width(&with(&[("ROJ_WIDTH", "5")]), None), 20);
    }

    #[test]
    fn colour_wraps_a_styled_span_and_drops_trailing_spaces() {
        let lines = vec![vec![
            Span::new("✗ failed", Style::RED),
            Span::new("   ", Style::PLAIN),
        ]];
        assert_eq!(paint(&lines, false), "✗ failed\n");
        assert_eq!(paint(&lines, true), "\u{1b}[31m✗ failed\u{1b}[0m\n");
    }
}
