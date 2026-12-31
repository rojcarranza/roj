//! The command list and the dispatch from a parsed command to the core.

mod add;
mod advise;
mod check;
mod doctor;
mod done;
mod forget;
mod handoff;
mod history;
mod import;
mod init;
mod learn;
mod ledger;
mod list;
mod load;
mod mcp;
mod named;
mod note;
mod outdated;
mod remove;
mod route;
mod run;
mod search;
mod setup;
mod show;
mod starter;
mod stats;
mod sync;
mod ticket;
mod tool;
mod r#try;
mod update;
mod upgrade;
mod version;
mod wiki;

use crate::cli::Cli;
use clap::builder::{StringValueParser, TypedValueParser};
use handoff::HandoffCmd;
use ledger::LedgerCmd;
use roj_core::{Ask, Ctx, Error, Kind, Output, harmless, harmless_lines};
use std::fmt::Write as _;
use std::io::{BufRead, IsTerminal, Read, Write};
use ticket::TicketCmd;
use tool::ToolCmd;
use wiki::{LinesCmd, WikiCmd};

/// The person's own words, as typed: Git Bash can change them on the way here.
fn words() -> impl TypedValueParser<Value = String> {
    StringValueParser::new().map(|words| roj_core::as_typed(&words))
}

/// What a command takes on standard input. A terminal has none to give, so a person who runs the
/// command by hand is told, and the program never waits for typing.
fn given(why: &str, next: &str) -> Result<String, Error> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err(Error::new(Kind::Usage, why).next(next));
    }
    let mut text = String::new();
    stdin
        .lock()
        .take(1 << 20)
        .read_to_string(&mut text)
        .map_err(|e| Error::io("standard input", &e))?;
    Ok(text)
}

#[derive(clap::Subcommand)]
pub(crate) enum Cmd {
    /// Register a source, a collection or one skill, or record which skill does a job
    Add(add::Args),
    /// Use one skill once without registering it
    Try(r#try::Args),
    /// Show what is registered, with state
    List(list::Args),
    /// Find registered skills, known collections and tools by text
    Search(search::Args),
    /// One skill or tool in detail
    Show(show::Args),
    /// Print where a registered skill's files are, and its text
    Load(load::Args),
    /// Remove skills; --undo restores the last removal
    Remove(remove::Args),
    /// Say what changed upstream, without changing anything
    Outdated(outdated::Args),
    /// Bring upstream changes in and keep your edits; --undo restores the last update
    Update(update::Args),
    /// Report problems and their fixes
    Doctor(doctor::Args),
    /// Name the skills and tools that fit a need
    Route(route::Args),
    /// Close the run a load started, with how it ended
    Done(done::Args),
    /// What this profile used, by project
    History(history::Args),
    /// How often each skill and tool was used, and what was not
    Stats(stats::Args),
    /// Delete journal lines this profile kept
    Forget(forget::Args),
    /// Push and pull this profile's journal through its private repository
    Sync(sync::Args),
    /// Set the profile and journal place, write the roj skill to agent hosts, propose checks
    Setup(setup::Args),
    /// Run the project's own format, lint and test commands from [checks]
    Check(check::Args),
    /// Keep the plan of a multi-step run in a file that outlives the chat
    Ledger(ledger::Args),
    /// Register, list, remove and allow tools
    Tool(tool::Args),
    /// Serve route, load, done and run over standard input and output, for hosts with no terminal
    Mcp(mcp::Args),
    /// Search your own documentation: folders of Markdown files, by section
    Wiki(wiki::Args),
    /// Read one Jira ticket, or your tickets in the open sprints, and change nothing there
    Ticket(ticket::Args),
    /// Start a registered tool after three checks; its output and exit code pass through
    Run(run::Args),
    /// Offer and record a handoff of big work to Infinitary's first mate
    Handoff(handoff::Args),
    /// Register the starter pack: nineteen skills, each at a pinned commit, and Roj's own collection
    Starter(starter::Args),
    /// Set this computer up in one go: the starter pack, the host skill files and doctor
    Init(init::Args),
    /// Add one line, in your own words, to your notes
    Note(note::Args),
    /// Propose note lines from what this profile chose, kept and dropped
    Learn(learn::Args),
    /// Your own notes that bear on a question, then Kun's
    Advise(advise::Args),
    /// Move the old tool's manifest and lock into Roj
    Import(import::Args),
    /// Upgrade roj itself to the newest release
    Upgrade,
    /// Print the version, commit and target
    Version,
}

pub(crate) fn run(
    cli: &Cli,
    progress: Option<Box<dyn roj_core::Progress>>,
) -> Result<Output, Error> {
    let scope = cli.scope();
    let command = match (&cli.command, cli.show_version) {
        (_, true) | (Some(Cmd::Version), _) => return Output::of(&version::result()),
        (Some(c), _) => c,
        (None, _) => return Err(Error::new(Kind::Usage, "no command given").next("roj --help")),
    };
    let mut ctx = Ctx::new(cli.root.clone(), profile_override(cli))?;
    if let Some(hook) = progress {
        ctx = ctx.with_progress(hook);
    }
    let chosen = named::choose(&mut ctx, cli, command)?;
    let mut answer = give(&ctx, cli, command, scope).map_err(|e| named::with_command(e, cli))?;
    if let Some(c) = &chosen {
        answer.say_profile(c);
    }
    Ok(answer)
}

fn give(
    ctx: &Ctx,
    cli: &Cli,
    command: &Cmd,
    scope: Option<roj_core::ScopeKind>,
) -> Result<Output, Error> {
    match command {
        Cmd::Add(a) => match &a.source {
            Some(source) => Output::of(&roj_core::add(
                ctx,
                &a.to_core(source, scope),
                &mut Terminal,
            )?),
            None => Output::of(&roj_core::prefer(ctx, &a.to_prefer(scope))?),
        },
        Cmd::Try(t) => Output::of(&roj_core::try_skill(ctx, &t.to_core())?),
        Cmd::List(l) => Output::of(&roj_core::list(ctx, &l.to_core(scope))?),
        Cmd::Search(s) => Output::of(&roj_core::search(ctx, &s.to_core())?),
        Cmd::Show(s) => Output::of(&roj_core::show(ctx, &s.to_core(scope))?),
        Cmd::Load(l) => Output::of(&roj_core::load(ctx, &l.to_core(scope))?),
        Cmd::Remove(r) if r.undo => Output::of(&roj_core::remove_undo(ctx, scope)?),
        Cmd::Remove(r) if r.unused => Output::of(&roj_core::remove_unused(
            ctx,
            &r.to_unused(scope),
            &mut Terminal,
        )?),
        Cmd::Remove(r) => Output::of(&roj_core::remove(ctx, &r.to_core(scope))?),
        Cmd::Outdated(o) => Output::of(&roj_core::outdated(ctx, &o.to_core(scope))?),
        Cmd::Update(u) if u.undo => Output::of(&roj_core::update_undo(ctx, scope)?),
        Cmd::Update(u) => Output::of(&roj_core::update(ctx, &u.to_core(scope), &mut |summary| {
            Terminal.confirm(summary, "Update anyway?")
        })?),
        Cmd::Doctor(d) => Output::of(&roj_core::doctor(ctx, &d.to_core())?),
        Cmd::Route(r) => Output::of(&roj_core::route(ctx, &r.to_core())?),
        Cmd::Done(d) => Output::of(&roj_core::done(ctx, &d.to_core())?),
        Cmd::History(h) => Output::of(&roj_core::history(ctx, &h.to_core())?),
        Cmd::Stats(s) => Output::of(&roj_core::stats(ctx, &s.to_core())?),
        Cmd::Forget(f) => Output::of(&roj_core::forget(ctx, &f.to_core(), &mut Terminal)?),
        Cmd::Sync(s) => Output::of(&roj_core::sync(ctx, &s.to_core())?),
        Cmd::Setup(s) => Output::of(&roj_core::setup(ctx, &s.to_core(cli.profile.as_deref()))?),
        Cmd::Check(c) => Output::of(&roj_core::check_run(ctx, &c.to_core())?),
        Cmd::Ledger(l) => match &l.command {
            LedgerCmd::New(n) => Output::of(&roj_core::ledger_new(ctx, &n.to_core()?)?),
            LedgerCmd::Show(i) => Output::of(&roj_core::ledger_show(ctx, &i.to_core())?),
            LedgerCmd::Revise(r) => Output::of(&roj_core::ledger_revise(ctx, &r.to_core()?)?),
            LedgerCmd::Design(d) => Output::of(&roj_core::ledger_design(ctx, &d.to_core())?),
            LedgerCmd::Step(s) => Output::of(&roj_core::ledger_step(ctx, &s.to_core())?),
            LedgerCmd::State(s) => Output::of(&roj_core::ledger_state(ctx, &s.to_core())?),
            LedgerCmd::Approve(a) => {
                Output::of(&roj_core::ledger_approve(ctx, &a.to_core(), &mut Terminal)?)
            }
            LedgerCmd::Page(i) => Output::of(&roj_core::ledger_page(ctx, &i.to_core())?),
            LedgerCmd::List(l) => Output::of(&roj_core::ledger_list(ctx, &l.to_core())?),
        },
        Cmd::Tool(t) => match &t.command {
            ToolCmd::Add(a) => Output::of(&roj_core::tool_add(ctx, &a.to_core(scope))?),
            ToolCmd::List => Output::of(&roj_core::tool_list(ctx, &tool::list(scope))?),
            ToolCmd::Remove(n) => Output::of(&roj_core::tool_remove(ctx, &n.to_remove(scope))?),
            ToolCmd::Allow(n) => Output::of(&roj_core::tool_allow(ctx, &n.to_core())?),
        },
        Cmd::Ticket(t) => match &t.command {
            TicketCmd::Read(r) => Output::of(&roj_core::ticket_read(ctx, &r.to_core())?),
            TicketCmd::Sprint(s) => Output::of(&roj_core::ticket_sprint(ctx, &s.to_core())?),
        },
        Cmd::Wiki(w) => in_wiki(ctx, &w.command),
        // The tool's own output is the result, so `main` runs it through `run_tool`.
        Cmd::Run(_) => Err(Error::new(Kind::Internal, "roj run is started by main")),
        Cmd::Mcp(_) => Err(Error::new(Kind::Internal, "roj mcp is started by main")),
        Cmd::Handoff(h) => match &h.command {
            HandoffCmd::Check => Output::of(&roj_core::handoff_check()),
            HandoffCmd::Begin(b) => Output::of(&roj_core::handoff_begin(ctx, &b.to_core())?),
            HandoffCmd::Record(r) => Output::of(&roj_core::handoff_record(ctx, &r.to_core())?),
        },
        Cmd::Starter(s) => {
            let done = roj_core::starter(ctx, &s.to_core(), &mut Terminal)?;
            Output::of(&roj_core::WithOwn::after(ctx, done)?)
        }
        Cmd::Init(i) => {
            let args = i.to_core(cli.profile.as_deref());
            let done = roj_core::init(ctx, &args, &mut Terminal)?;
            Output::of(&roj_core::WithOwn::before(ctx, done)?)
        }
        Cmd::Import(i) => Output::of(&roj_core::import(ctx, &i.to_core(), &mut Terminal)?),
        Cmd::Note(n) => Output::of(&roj_core::note(ctx, &n.to_core(), &mut Terminal)?),
        Cmd::Learn(l) => Output::of(&roj_core::learn(ctx, &l.to_core(), &mut Terminal)?),
        Cmd::Advise(a) => Output::of(&roj_core::advise(ctx, &a.to_core())?),
        Cmd::Upgrade => Output::of(&roj_core::upgrade(ctx, &upgrade::args())?),
        Cmd::Version => Output::of(&version::result()),
    }
}

fn in_wiki(ctx: &Ctx, command: &WikiCmd) -> Result<Output, Error> {
    match command {
        WikiCmd::Add(a) => Output::of(&roj_core::wiki_add(ctx, &a.to_core())?),
        WikiCmd::Search(s) => Output::of(&roj_core::wiki_search(ctx, &s.to_core())?),
        WikiCmd::Read(r) => Output::of(&roj_core::wiki_read(ctx, &r.to_core())?),
        WikiCmd::List => Output::of(&roj_core::wiki_list(ctx)?),
        WikiCmd::Update(u) => Output::of(&roj_core::wiki_update(ctx, u.name.as_deref())?),
        WikiCmd::Remove(r) => Output::of(&roj_core::wiki_remove(ctx, &r.name)?),
        WikiCmd::Lines(l) => match &l.command {
            LinesCmd::Next(n) => Output::of(&roj_core::wiki_lines_next(ctx, &n.to_core())?),
            LinesCmd::Save => Output::of(&roj_core::wiki_lines_save(ctx, &wiki::given_lines()?)?),
        },
    }
}

/// The two commands whose standard output is not a Roj result: `roj run`, where it is the
/// tool's own, and `roj mcp`, where it is the protocol. Returns the exit code, or none for any
/// other command. What Roj itself has to say about a run goes to standard error.
pub(crate) fn raw_stdout(cli: &Cli) -> Option<Result<i32, Error>> {
    let command = cli.command.as_ref()?;
    if !matches!(command, Cmd::Run(_) | Cmd::Mcp(_)) {
        return None;
    }
    Some(
        Ctx::new(cli.root.clone(), profile_override(cli)).and_then(|mut ctx| match command {
            Cmd::Run(args) => {
                let chosen = named::choose(&mut ctx, cli, command)?;
                if let Some(c) = chosen.filter(|_| !cli.quiet) {
                    warn(&c.line());
                }
                let done = roj_core::run(&ctx, &args.to_core(), &mut run::Passthrough)
                    .map_err(|e| named::with_command(e, cli))?;
                if let Some(why) = &done.record_error {
                    warn(&format!("roj could not record this run: {why}"));
                }
                Ok(done.exit_code)
            }
            _ => roj_core::mcp(ctx).map(|()| 0),
        }),
    )
}

/// A notice about the run, on standard error. A failed write is let go, because `eprintln!`
/// would panic and lose the tool's exit code.
fn warn(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The profile the flag or `ROJ_PROFILE` names. Read here and not by clap so that `roj setup`
/// can tell the flag from the environment: only the flag changes the machine's profile.
fn profile_override(cli: &Cli) -> Option<String> {
    cli.profile
        .clone()
        .or_else(|| std::env::var("ROJ_PROFILE").ok().filter(|p| !p.is_empty()))
}

/// Asks on the terminal. With no terminal every answer is no, so a script passes `--yes` or
/// `--prefer` instead of waiting.
struct Terminal;

impl Terminal {
    fn answer(question: &str) -> Option<String> {
        let stdin = std::io::stdin();
        if !stdin.is_terminal() {
            return None;
        }
        // Standard error, so a result read from standard output stays whole.
        answer_to(question, &mut std::io::stderr(), &mut stdin.lock())
    }
}

/// Puts `question` on `out` and reads one line of answer. A question that could not be written
/// whole gets no answer and none is read: nobody knows what a yes would be to, and waiting for
/// one would look like a hang.
fn answer_to(question: &str, out: &mut impl Write, input: &mut impl BufRead) -> Option<String> {
    out.write_all(question.as_bytes())
        .and_then(|()| out.flush())
        .ok()?;
    let mut answer = String::new();
    input.read_line(&mut answer).ok()?;
    Some(answer.trim().to_string())
}

fn yes_no_text(summary: &str, question: &str) -> String {
    format!("{}\n{} [y/N] ", harmless_lines(summary), harmless(question))
}

fn choice_text(question: &str, options: &[String]) -> String {
    let mut text = format!("{}\n", harmless(question));
    for (n, o) in options.iter().enumerate() {
        let _ = writeln!(text, "  {}) {}", n + 1, harmless(o));
    }
    text.push_str("Number, or Enter to decide later: ");
    text
}

impl Ask for Terminal {
    fn confirm(&mut self, summary: &str, question: &str) -> bool {
        Self::answer(&yes_no_text(summary, question)).is_some_and(|a| a.eq_ignore_ascii_case("y"))
    }

    fn choose(&mut self, question: &str, options: &[String]) -> Option<usize> {
        let picked: usize = Self::answer(&choice_text(question, options))?
            .parse()
            .ok()?;
        picked.checked_sub(1).filter(|n| *n < options.len())
    }
}

#[cfg(test)]
mod tests {
    //! Intent: issue #74, text from a fetched repository never reaches a terminal as control
    //! characters; a question names its scripts and skills. Layer: unit, because the text of a
    //! question is a function of its words.
    //! Intent: a question roj cannot write to standard error counts as a no (found while fixing
    //! issue #78). Layer: unit, because only a stand-in stream fails at a chosen byte.
    use super::{answer_to, choice_text, yes_no_text};
    use std::io::{self, Write};

    /// A stream that takes `room` bytes, then fails; `lost_in_flush` fails only once the bytes
    /// it took are flushed.
    struct FailsAfter {
        room: usize,
        lost_in_flush: bool,
    }

    impl Write for FailsAfter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.room == 0 {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            let taken = buf.len().min(self.room);
            self.room -= taken;
            Ok(taken)
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.lost_in_flush {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        }
    }

    #[test]
    fn a_question_cut_short_at_any_byte_takes_no_answer_and_reads_none() {
        let question = yes_no_text(
            "Add to OPINIONS.md for profile work: I prefer small pull requests",
            "Write it?",
        );
        let ask = |room, lost_in_flush| {
            let mut typed = "y\n".as_bytes();
            let mut out = FailsAfter {
                room,
                lost_in_flush,
            };
            let answer = answer_to(&question, &mut out, &mut typed);
            (answer, typed)
        };
        for room in 0..question.len() {
            assert_eq!(ask(room, false), (None, "y\n".as_bytes()), "{room} bytes");
        }
        assert_eq!(ask(question.len(), true), (None, "y\n".as_bytes()), "flush");
        assert_eq!(ask(question.len(), false), (Some("y".into()), &b""[..]));
    }

    #[test]
    fn a_question_writes_out_the_control_characters_of_what_it_names() {
        assert_eq!(
            yes_no_text(
                "pack changes 1 skill\nscripts changed: run\u{1b}[2K.sh",
                "Update anyway?"
            ),
            "pack changes 1 skill\nscripts changed: run\\u{1b}[2K.sh\nUpdate anyway? [y/N] "
        );
        assert_eq!(
            choice_text(
                "Which skill does review?",
                &["pack/review\u{1b}[8m".into(), "pack/look\n  3) x".into()]
            ),
            "Which skill does review?\n  1) pack/review\\u{1b}[8m\n  2) pack/look\\n  3) x\nNumber, or Enter to decide later: "
        );
    }
}
