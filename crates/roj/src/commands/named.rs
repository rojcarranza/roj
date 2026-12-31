//! The wiki or run a command names, which can say what profile it works in (ADR-0050).

use super::Cmd;
use super::handoff::HandoffCmd;
use super::ledger::LedgerCmd;
use super::wiki::{Args, LinesCmd, WikiCmd};
use crate::cli::Cli;
use roj_core::{Chosen, Ctx, Error, Named, RunCommand};
use std::ffi::OsString;

/// What the core's hints say where they cannot give the command whole.
const PLACEHOLDER: &str = "<the same command>";

/// The one wiki or run that the command names. `wiki lines save` names one on each line it is
/// given, so the core looks for those itself.
fn named(command: &Cmd) -> Option<Named<'_>> {
    match command {
        Cmd::Load(l) => Some(Named::Run(l.run.as_deref()?, RunCommand::Load)),
        Cmd::Run(r) => Some(Named::Run(r.run.as_deref()?, RunCommand::Run)),
        Cmd::Ticket(t) => Some(Named::Run(t.command.run()?, RunCommand::Run)),
        Cmd::Done(d) => Some(Named::Run(&d.run, RunCommand::Done)),
        Cmd::Ledger(l) => match &l.command {
            LedgerCmd::Step(s) => Some(Named::Run(&s.id, RunCommand::Step)),
            _ => None,
        },
        Cmd::Handoff(h) => match &h.command {
            HandoffCmd::Record(r) => Some(Named::Run(r.run.as_deref()?, RunCommand::Handoff)),
            _ => None,
        },
        Cmd::Wiki(Args {
            command: WikiCmd::Search(s),
        }) => Some(Named::WikiToSearch(s.wiki.as_deref()?)),
        Cmd::Wiki(w) => Some(Named::Wiki(match &w.command {
            WikiCmd::Read(r) => r.page.split_once(':')?.0,
            WikiCmd::Update(u) => u.name.as_deref()?,
            WikiCmd::Remove(r) => &r.name,
            WikiCmd::Lines(l) => match &l.command {
                LinesCmd::Next(n) => n.wiki.as_deref()?,
                LinesCmd::Save => return None,
            },
            _ => return None,
        })),
        _ => None,
    }
}

/// Makes `ctx` run as the one profile that has what the command names, when none is set.
pub(super) fn choose(ctx: &mut Ctx, cli: &Cli, command: &Cmd) -> Result<Option<Chosen>, Error> {
    named(command).map_or(Ok(None), |n| ctx.find_profile(n, &typed(cli)))
}

/// Gives a hint that says "the same command" that command, so the line works as it stands.
pub(super) fn with_command(mut err: Error, cli: &Cli) -> Error {
    if let Some(next) = &mut err.next
        && next.starts_with("roj --profile ")
        && next.contains(PLACEHOLDER)
    {
        *next = next.replace(PLACEHOLDER, &typed(cli));
    }
    err
}

/// This command as a shell takes it, without `roj` and the profile it was given.
fn typed(cli: &Cli) -> String {
    again(std::env::args_os().skip(1), cli.profile.is_some())
}

/// The placeholder stands for a word that no line can carry: one that is not Unicode, or holds
/// a line end, which a hint writes out as `\n`.
fn again(args: impl Iterator<Item = OsString>, mut has_profile: bool) -> String {
    let mut words = Vec::new();
    let mut args = args;
    while let Some(arg) = args.next() {
        let Some(arg) = arg.to_str().filter(|a| !a.contains(char::is_control)) else {
            return PLACEHOLDER.into();
        };
        // Only the first is Roj's: a later one is an argument of the tool that `roj run` starts.
        if has_profile && (arg == "--profile" || arg.starts_with("--profile=")) {
            has_profile = false;
            if arg == "--profile" {
                args.next();
            }
            continue;
        }
        words.push(roj_core::shell_word(&roj_core::as_typed(arg)));
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    //! Intent: issue #220, a hint gives one full command for each profile. Layer: unit, because
    //! the command is a function of the arguments; `profile_by_name` types it end to end.
    use super::{PLACEHOLDER, again};
    use std::ffi::OsString;

    #[test]
    fn a_command_comes_back_whole_without_the_profile_it_was_given() {
        let given = |args: &[&str], has: bool| again(args.iter().map(OsString::from), has);
        let update = ["wiki", "update", "pst"];
        assert_eq!(given(&update, false), "wiki update pst");
        for args in [
            &["--profile", "home", "wiki", "update", "pst"][..],
            &["wiki", "update", "pst", "--profile=home"],
        ] {
            assert_eq!(given(args, true), "wiki update pst");
        }
        assert_eq!(
            given(&["done", "--run", "k7", "--note", "it's $HOME"], false),
            r"done --run k7 --note 'it'\''s $HOME'"
        );
        let tool = [
            "run",
            "--profile",
            "a",
            "--run",
            "k7",
            "aws",
            "--profile",
            "b",
        ];
        assert_eq!(given(&tool, true), "run --run k7 aws --profile b");
        assert_eq!(
            given(&["run", "aws", "--profile", "b"], false),
            "run aws --profile b"
        );
        assert_eq!(given(&["load", "--need", "two\nlines"], false), PLACEHOLDER);
    }
}
