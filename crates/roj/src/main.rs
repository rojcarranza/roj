//! The thin program: read arguments, call `roj-core`, print the typed result.

mod cli;
mod commands;
mod look;
mod progress;

use clap::error::ErrorKind;
use clap::{CommandFactory, Parser};
use cli::{Cli, FormatArg};
use roj_core::{Error, Format, Kind, Output, error_lines, render_error};
use std::ffi::OsString;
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
/// With colour off the stream strips every escape sequence. The text's own control characters,
/// and those that reorder or hide text, are written out before they get here
/// (`roj_core::harmless`), so nothing a skill's author wrote is acted on or lost. A closed pipe
/// is not an error worth a message.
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

/// Writes agent lines or JSON to standard output, byte for byte. `print!` panics when a write
/// fails. A closed pipe is the reader's choice, so it is no failure here; any other error is
/// returned, because a script would take a result cut short by a full disk for a whole one.
fn write_stdout(text: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

/// Prints an error where its format sends it: JSON on standard output, which is where a
/// script reads it; the rest on standard error. When that write fails there is nowhere left to
/// say so, and the exit code still tells.
fn print_error(err: &Error, format: Format, look: &Look) {
    match format {
        Format::Json => {
            let _ = write_stdout(&render_error(err, format));
        }
        Format::Agent => {
            let _ = write!(std::io::stderr(), "{}", render_error(err, format));
        }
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
fn usage_error(e: &clap::Error) -> ExitCode {
    let raw: Vec<OsString> = std::env::args_os().collect();
    // Lossy, because `std::env::args` panics on an argument that is not valid Unicode, which is
    // one of the errors printed here. The flags looked for below are plain ASCII.
    let args: Vec<String> = raw
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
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
    let err = Error::new(Kind::Usage, usage_message(e, raw)).next("roj --help");
    match format {
        // A person keeps clap's own message, with its colour when the terminal has it.
        Format::Text if look.color_err => {
            emit(std::io::stderr(), &e.render().ansi().to_string(), true);
        }
        Format::Text => {
            let _ = write!(std::io::stderr(), "{e}");
        }
        _ => print_error(&err, format, &look),
    }
    ExitCode::from(err.kind.exit_code())
}

/// The message of an argument error in agent and JSON output, from the error clap gave for
/// `args`, the whole command line.
fn usage_message(e: &clap::Error, args: Vec<OsString>) -> String {
    // A command whose subcommand is required shows its help in place of an error when nothing
    // follows it. Text keeps that help; here, parsing again with that switch off gets the error
    // itself, which names the subcommands.
    if e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        && let Err(missing) = without_help_for_missing(Cli::command()).try_get_matches_from(args)
    {
        return one_line(&missing);
    }
    one_line(e)
}

/// `cmd` and every command under it with clap's help-in-place-of-an-error switch off.
fn without_help_for_missing(cmd: clap::Command) -> clap::Command {
    let names: Vec<String> = cmd
        .get_subcommands()
        .map(|s| s.get_name().to_string())
        .collect();
    names
        .iter()
        .fold(cmd.arg_required_else_help(false), |cmd, name| {
            cmd.mut_subcommand(name, without_help_for_missing)
        })
}

/// Clap's message on one line, as an agent's `message:` line must be.
/// Clap writes blocks apart by a blank line: the error, with its detail on indented lines
/// under it (the missing arguments, the possible values, the subcommands); then any tips; then
/// the usage and the pointer to `--help`, which are left out because `next` names `roj --help`.
fn one_line(e: &clap::Error) -> String {
    let rendered = e.to_string();
    let mut blocks = rendered
        .split("\n\n")
        .filter(|b| !b.starts_with("Usage:") && !b.starts_with("For more information"));
    let mut lines = blocks.next().unwrap_or_default().lines();
    let first = lines.next().unwrap_or_default();
    let mut message = first.strip_prefix("error: ").unwrap_or(first).to_string();
    let detail: Vec<&str> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
    if !detail.is_empty() {
        message = format!("{message} {}", detail.join(", "));
    }
    for tip in blocks
        .flat_map(str::lines)
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        message = format!("{message}; {tip}");
    }
    if message.is_empty() {
        "bad arguments".to_string()
    } else {
        message
    }
}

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
                } else if let Err(e) = write_stdout(&text) {
                    // In agent lines whatever the format, because they go to standard error and
                    // JSON would go to the stream that just failed.
                    let err = Error::io("cannot write the result to standard output", &e);
                    print_error(&err, Format::Agent, &look);
                    return ExitCode::from(err.kind.exit_code());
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

#[cfg(test)]
mod tests {
    //! Intent: an argument error's agent and JSON message keeps what clap writes after its
    //! first line (issue #77: a command run without a required argument says which argument is
    //! missing, not a message that ends in a colon). Layer: unit, because the message is a
    //! function of the command line, and the real command tree gives every case.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use clap::error::{ContextKind, ContextValue};

    fn argv(args: &[&str]) -> Vec<OsString> {
        std::iter::once("roj")
            .chain(args.iter().copied())
            .map(OsString::from)
            .collect()
    }

    /// The message main prints for `roj <args>`, or None when the arguments parse.
    fn message_for(args: &[&str]) -> Option<String> {
        let e = Cli::command().try_get_matches_from(argv(args)).err()?;
        Some(usage_message(&e, argv(args)))
    }

    /// Every command path below `cmd`, such as `["tool", "add"]`, leaving out clap's `help`.
    fn paths(cmd: &clap::Command, prefix: &[String], out: &mut Vec<Vec<String>>) {
        for sub in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
            let mut path = prefix.to_vec();
            path.push(sub.get_name().to_string());
            paths(sub, &path, out);
            out.push(path);
        }
    }

    /// Source: issue #77, for every command roj has, and the agent format's rule that a failure
    /// is three lines (tech spec chapter 6), so the message never spills onto a second line.
    #[test]
    fn every_command_run_without_its_arguments_names_what_is_missing_on_one_line() {
        let mut all = Vec::new();
        paths(&Cli::command(), &[], &mut all);
        let mut missing = Vec::new();
        for path in &all {
            let args: Vec<&str> = path.iter().map(String::as_str).collect();
            if let Some(unknown) = message_for(&[&args[..], &["--frobnicate"]].concat()) {
                assert!(!unknown.contains('\n'), "{path:?}: {unknown}");
            }
            let Err(e) = Cli::command().try_get_matches_from(argv(&args)) else {
                continue;
            };
            let message = usage_message(&e, argv(&args));
            assert!(!message.contains('\n'), "{path:?}: {message}");
            assert!(!message.ends_with(':'), "{path:?}: {message}");
            if e.kind() == ErrorKind::MissingRequiredArgument {
                let Some(ContextValue::Strings(names)) = e.get(ContextKind::InvalidArg) else {
                    panic!("{path:?}: clap named no missing argument");
                };
                assert!(!names.is_empty(), "{path:?}");
                assert_eq!(
                    message,
                    format!(
                        "the following required arguments were not provided: {}",
                        names.join(", ")
                    ),
                    "{path:?}"
                );
            } else {
                let lead = format!(
                    "'roj {}' requires a subcommand but one was not provided [subcommands: ",
                    path.join(" ")
                );
                assert!(message.starts_with(&lead), "{path:?}: {message}");
            }
            missing.push(path.join(" "));
        }
        // The commands the issue names are reached, so the walk cannot pass by finding none.
        for named in ["load", "search", "show", "try", "tool", "tool add"] {
            assert!(missing.iter().any(|m| m == named), "{named}: {missing:?}");
        }
    }

    /// Source: issue #77's open question: clap's other errors whose detail sits after the
    /// first line lose it the same way.
    #[test]
    fn a_list_of_values_or_a_tip_after_clap_s_first_line_stays_in_the_message() {
        assert_eq!(
            message_for(&["list", "--format", "bogus"]).unwrap(),
            "invalid value 'bogus' for '--format <FORMAT>' [possible values: text, json, agent]"
        );
        assert_eq!(
            message_for(&["lis"]).unwrap(),
            "unrecognized subcommand 'lis'; tip: a similar subcommand exists: 'list'"
        );
    }
}
