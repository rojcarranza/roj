//! The thin program: read arguments, call `roj-core`, print the typed result.

mod cli;
mod commands;
mod look;
mod progress;

use clap::Parser;
use cli::{Cli, FormatArg};
use roj_core::{Error, Format, Kind, Output, error_lines, render_error};
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// How a person reads this run's output, decided once from the environment.
struct Look {
    width: usize,
    /// Colour on standard output.
    color_out: bool,
    /// Colour on standard error, where text errors go.
    color_err: bool,
}

impl Look {
    fn read(no_color_flag: bool) -> Look {
        Look {
            width: look::width(&env, look::terminal_width()),
            color_out: look::use_color(std::io::stdout().is_terminal(), no_color_flag, &env),
            color_err: look::use_color(std::io::stderr().is_terminal(), no_color_flag, &env),
        }
    }
}

fn format_for(agent: bool, flag: Option<&str>) -> Format {
    look::pick_format(agent, flag, std::io::stdout().is_terminal(), &env)
}

/// Writes `text` to a stream. Painted text goes through `anstream`, which turns on escape
/// codes in a Windows console that has them off and draws them the old way where it cannot.
/// With colour off the stream strips every escape sequence and control character from the text,
/// including any in a skill's description; with colour on they pass through as written. A closed pipe is not an error worth a message.
fn emit<S>(stream: S, text: &str, color: bool)
where
    S: anstream::stream::RawStream + anstream::stream::AsLockedWrite,
{
    let choice = if color {
        anstream::ColorChoice::Always
    } else {
        anstream::ColorChoice::Never
    };
    let mut out = anstream::AutoStream::new(stream, choice);
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
}

/// Prints an error where its format sends it: JSON on standard output, which is where a
/// script reads it; the rest on standard error.
#[allow(clippy::print_stdout, clippy::print_stderr)] // the program prints its own errors
fn print_error(err: &Error, format: Format, look: &Look) {
    match format {
        Format::Json => print!("{}", render_error(err, format)),
        Format::Agent => eprint!("{}", render_error(err, format)),
        Format::Text => emit(
            std::io::stderr(),
            &look::paint(
                &error_lines(&err.message, err.next.as_deref(), look.width),
                look.color_err,
            ),
            look.color_err,
        ),
    }
}

/// Prints an argument error in the format asked for, read from the raw arguments because
/// parsing failed before the flags were understood.
#[allow(clippy::print_stdout, clippy::print_stderr)] // the program prints its own errors
fn usage_error(e: &clap::Error) -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let from_args = args.iter().enumerate().find_map(|(n, a)| {
        a.strip_prefix("--format=").map(str::to_string).or_else(|| {
            (a == "--format")
                .then(|| args.get(n + 1).cloned())
                .flatten()
        })
    });
    let flag = from_args.or_else(|| std::env::var("ROJ_FORMAT").ok());
    let format = format_for(args.iter().any(|a| a == "--agent"), flag.as_deref());
    let look = Look::read(args.iter().any(|a| a == "--no-color"));
    let message = e.to_string();
    let first = message
        .lines()
        .next()
        .unwrap_or("bad arguments")
        .trim_start_matches("error: ")
        .to_string();
    let err = Error::new(Kind::Usage, first).next("roj --help");
    match format {
        // A person keeps clap's own message, with its colour when the terminal has it.
        Format::Text if look.color_err => {
            emit(std::io::stderr(), &e.render().ansi().to_string(), true);
        }
        Format::Text => eprint!("{message}"),
        _ => print_error(&err, format, &look),
    }
    ExitCode::from(err.kind.exit_code())
}

#[allow(clippy::print_stdout, clippy::print_stderr)] // the program prints its own results
fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            // --help and --version are not failures; clap prints them itself.
            if !e.use_stderr() {
                e.exit();
            }
            return usage_error(&e);
        }
    };
    let flag = cli.format.map(|f| match f {
        FormatArg::Json => "json",
        FormatArg::Agent => "agent",
        FormatArg::Text => "text",
    });
    let format = format_for(cli.agent, flag);
    let look = Look::read(cli.no_color);
    if let Some(result) = commands::raw_stdout(&cli) {
        return match result {
            // A tool's own exit code, including a Windows code above 255, passes through as is.
            Ok(code) => std::process::exit(code),
            Err(err) => {
                print_error(&err, format, &look);
                ExitCode::from(err.kind.exit_code())
            }
        };
    }
    let hook: Option<Box<dyn roj_core::Progress>> = progress::wanted(
        std::io::stderr().is_terminal(),
        format == Format::Text,
        cli.quiet,
    )
    .then(|| {
        // Escape codes pass through only when colour is on; otherwise the line has none.
        let choice = if look.color_err {
            anstream::ColorChoice::Always
        } else {
            anstream::ColorChoice::Never
        };
        let stream = anstream::AutoStream::new(std::io::stderr(), choice);
        Box::new(progress::Line::new(stream, look.width, look.color_err))
            as Box<dyn roj_core::Progress>
    });
    match commands::run(&cli, hook) {
        Ok(out) => {
            if !cli.quiet || out.exit_code() != 0 {
                let text = render(&out, format, &look);
                if format == Format::Text {
                    emit(std::io::stdout(), &text, look.color_out);
                } else {
                    print!("{text}");
                }
            }
            ExitCode::from(out.exit_code())
        }
        Err(err) => {
            print_error(&err, format, &look);
            ExitCode::from(err.kind.exit_code())
        }
    }
}

fn render(out: &Output, format: Format, look: &Look) -> String {
    match format {
        Format::Text => look::paint(&out.text_lines(look.width), look.color_out),
        _ => out.render(format),
    }
}
