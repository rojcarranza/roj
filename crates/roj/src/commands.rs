//! The command list and the dispatch from a parsed command to the core.

mod add;
mod doctor;
mod list;
mod load;
mod outdated;
mod remove;
mod update;
mod version;

use crate::cli::Cli;
use roj_core::{Ctx, Error, Kind, Output, Report};
use std::io::{IsTerminal, Write};

#[derive(clap::Subcommand)]
pub(crate) enum Cmd {
    /// Register a source, a collection or one skill
    Add(add::Args),
    /// Show what is registered, with state
    List(list::Args),
    /// Print where a registered skill's files are, ready to read
    Load(load::Args),
    /// Remove skills; --undo restores the last removal
    Remove(remove::Args),
    /// Say what changed upstream, without changing anything
    Outdated(outdated::Args),
    /// Bring upstream changes in and keep your edits; --undo restores the last update
    Update(update::Args),
    /// Report problems and their fixes
    Doctor(doctor::Args),
    /// Print the version, commit and target
    Version,
}

pub(crate) fn run(cli: &Cli) -> Result<Output, Error> {
    let scope = cli.scope();
    let command = match (&cli.command, cli.show_version) {
        (_, true) | (Some(Cmd::Version), _) => return Output::of(&version::result()),
        (Some(c), _) => c,
        (None, _) => return Err(Error::new(Kind::Usage, "no command given").next("roj --help")),
    };
    let ctx = Ctx::new(cli.root.clone())?;
    match command {
        Cmd::Add(a) => print(roj_core::add(&ctx, &a.to_core(scope), &mut |summary| {
            ask_on_terminal(summary, "Register anyway?")
        })),
        Cmd::List(l) => print(roj_core::list(&ctx, &l.to_core(scope))),
        Cmd::Load(l) => print(roj_core::load(&ctx, &l.to_core(scope))),
        Cmd::Remove(r) if r.undo => print(roj_core::remove_undo(&ctx, scope)),
        Cmd::Remove(r) => print(roj_core::remove(&ctx, &r.to_core(scope))),
        Cmd::Outdated(o) => print(roj_core::outdated(&ctx, &o.to_core(scope))),
        Cmd::Update(u) if u.undo => print(roj_core::update_undo(&ctx, scope)),
        Cmd::Update(u) => print(roj_core::update(&ctx, &u.to_core(scope), &mut |summary| {
            ask_on_terminal(summary, "Update anyway?")
        })),
        Cmd::Doctor(d) => print(roj_core::doctor(&ctx, &d.to_core())),
        Cmd::Version => Output::of(&version::result()),
    }
}

/// Turns any command's typed result into the output the program prints.
fn print<R: Report>(result: Result<R, Error>) -> Result<Output, Error> {
    Output::of(&result?)
}

/// Asks on the terminal; with no terminal the answer is no, so a script needs `--yes`.
#[allow(clippy::print_stderr)] // the prompt is the program's own terminal output
fn ask_on_terminal(summary: &str, question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{summary}\n{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && answer.trim().eq_ignore_ascii_case("y")
}
