//! The thin program: read arguments, call `roj-core`, print the typed result.

mod cli;
mod commands;

use clap::Parser;
use cli::{Cli, FormatArg};
use roj_core::{Error, Format, Kind, render_error};
use std::io::IsTerminal;
use std::process::ExitCode;

/// The one rule for the output format: --agent, then --format, then the terminal.
fn pick_format(agent: bool, flag: Option<&str>) -> Format {
    if agent {
        return Format::Agent;
    }
    match flag {
        Some("json") => Format::Json,
        Some("agent") => Format::Agent,
        Some("text") => Format::Text,
        _ if std::io::stdout().is_terminal() => Format::Text,
        _ => Format::Agent,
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
    let format = pick_format(args.iter().any(|a| a == "--agent"), flag.as_deref());
    let message = e.to_string();
    let first = message
        .lines()
        .next()
        .unwrap_or("bad arguments")
        .trim_start_matches("error: ")
        .to_string();
    let err = Error::new(Kind::Usage, first).next("roj --help");
    match format {
        Format::Json => print!("{}", render_error(&err, format)),
        Format::Agent => eprint!("{}", render_error(&err, format)),
        Format::Text => eprint!("{message}"),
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
    let format = pick_format(cli.agent, flag);
    if let Some(result) = commands::raw_stdout(&cli) {
        return match result {
            // A tool's own exit code, including a Windows code above 255, passes through as is.
            Ok(code) => std::process::exit(code),
            Err(err) => {
                if format == Format::Json {
                    print!("{}", render_error(&err, format));
                } else {
                    eprint!("{}", render_error(&err, format));
                }
                ExitCode::from(err.kind.exit_code())
            }
        };
    }
    match commands::run(&cli) {
        Ok(out) => {
            if !cli.quiet || out.exit_code() != 0 {
                print!("{}", out.render(format));
            }
            ExitCode::from(out.exit_code())
        }
        Err(err) => {
            // JSON is read from standard output, errors included (spec chapter 6).
            if format == Format::Json {
                print!("{}", render_error(&err, format));
            } else {
                eprint!("{}", render_error(&err, format));
            }
            ExitCode::from(err.kind.exit_code())
        }
    }
}
