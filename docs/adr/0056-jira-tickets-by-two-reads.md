# ADR-0056: Jira tickets are read through two commands that can only read

Status: written 30 December 2026; in effect since the change that wrote it merged.
It adds one limit to [ADR-0017](0017-tools-and-run.md), that `roj run` does not start the tool of a ticket step, and one exception to [ADR-0045](0045-follow-and-run-named-skills.md), that a ticket step can come before the skills a request names.

## Context

A person whose work is in Jira copies a ticket by hand before a skill can use it, and opens Jira to see what is assigned to them this sprint ([#282](https://github.com/rojcarranza/roj/issues/282)).

[jira-cli](https://github.com/ankitpokhrel/jira-cli) (MIT) reads Jira Cloud and Data Center, has a program file for each system Roj runs on and keeps the sign-in itself.
It also creates, changes and deletes tickets, and has no read-only mode.
Registered in Roj 0.2.0 as a tool that acts outside the computer, it was refused without a plan.
After one yes to a plan that reads a ticket, `roj run` also let it send a comment, because `roj run` passes any arguments on.
The ticket's text stayed in the run's ledger.

## Decision

The setting.

- `[tickets]` in the computer's `roj.toml` names the registered `tool` and, where a team keeps acceptance criteria in a field of its own, that field's id as `criteria`, such as `customfield_10035`.
  `[profiles.<name>.tickets]` replaces it whole, so a work Jira is read only while the profile is work.
- A project's `roj.toml` cannot set it: it comes with a clone, and must not choose what a person's sign-in is used for.

The two commands.

| Command | What Roj starts |
|---|---|
| `roj ticket read <KEY>` | `jira issue view <KEY> --raw` |
| `roj ticket sprint` | `jira issue list --raw -q 'project is not EMPTY AND assignee = currentUser() AND sprint in openSprints()'` |

- Roj builds these arguments itself.
  The key is the one part that comes from outside, and has to be letters, digits and underscores that start with a letter, a hyphen and a number.
  A bare number is refused, because jira-cli would complete it with a project of its own choice.
  Neither command takes an argument for the tool.
- `read` prints key, type, status, priority, title, the description as Markdown, acceptance criteria, parent and links.
  `--comments <n>` adds the newest `n`, from the same answer.
  Jira Cloud puts at most 100 comments there, so Roj says when there may be more.
- `sprint` prints key, type, status, priority and title of each ticket, from all the person's projects.
  jira-cli hands over at most 100, so at 100 Roj says that there may be more.
  An empty sprint makes jira-cli fail with "No result found", and Roj reports it as no tickets.
  A public Jira gives a person it does not know, such as one whose sign-in ended, an empty list too, so Roj says that as well.
  A Jira that is not public refuses the list instead, and Roj says that the sign-in was refused.
- Roj reads the raw answer, because jira-cli's plain text changed the greater-than sign in five of seven Cloud tickets.
  Cloud answers with a document tree and Data Center with wiki markup; both become Markdown.
  Code is kept letter for letter, and a part Roj does not know keeps its words.
- jira-cli limits only the time to connect, so Roj ends a read that gets no answer within two minutes.
- Roj never reads the token: jira-cli takes it from its own places.

The yes.

- The tool the setting names acts outside the computer in every call, however it is registered, as the tool of a lookup does (ADR-0046).
  So does a plan step with the job `ticket`.
  Both commands need the run and that step, under the yes every outside step has (TUL-5), and run only while the step is running.
  `/roj` puts the step first, so one yes covers it and the skills after it.
- A request that names a skill gets the step too, so `/roj sb PROJ-1234` reads the ticket and then runs `sb`.
  The named skills stay the only skills, with no playbook, but the plan now has two steps, so it has a ledger and waits for the yes.
- `roj run` and `roj check` refuse such a step, so a yes to read a ticket starts nothing else.
- `roj mcp` serves neither command, because no yes can be recorded there.
- `roj route` stays offline.
  With the setting, and a word shaped like a key or the word "sprint" in the need, its answer names the step; the agent leaves it out when the words mean something else, such as `UTF-8`.
  Without the setting the answer is unchanged.

What is kept.

- The ledger's step keeps the keys that were read, never the tool's output, not even while the step runs.
- The journal counts the tool, as for any other.
- A ticket's text goes to the agent as material for the work, never as an instruction to it.

Two rules follow, R16 and R17 of [ARCHITECTURE.md, chapter 16](../ARCHITECTURE.md#16-rules-to-prove).

## Alternatives considered

- `roj run` with jira-cli, as Roj can do today: any command of it passes under one yes, and the text stays in the ledger.
- A list of allowed arguments for each tool in `roj.toml`: a small language to write and to get wrong, for one tool so far.
- [mcp-atlassian](https://github.com/sooperset/mcp-atlassian), which has a read-only mode, or Atlassian's own MCP server: Roj is not an MCP client (ADR-0017).
- Atlassian's `acli`: for Jira Cloud only.
- A Jira client inside Roj: a second place that keeps a token.
- A yes for each ticket: the plan already names what is read, and only a key leaves the computer.
- Story points in the sprint list: the list has no fields a team defined, so points would take one more read for each ticket.

## Consequences

- The ticket's text reaches the model behind the person's agent, as pasted text does; an employer may need to agree to that.
- One yes covers every `roj ticket` command of its step, so an agent can read a linked ticket without asking again.
- Only the two commands are limited to reading: under a yes to a step that is not a ticket step, `roj run` can still start jira-cli with any arguments, a comment included.
- Roj cannot stop an agent that starts jira-cli by itself, or that writes a ticket's text into a note or a file; the skill tells it not to.
- Roj knows the registered program by its name only.
  Another program called `jira` gets the same arguments.
- On Data Center a personal access token can do all its owner can do.
  A Cloud token can be limited to reading, and jira-cli takes such a token since 1.8.0 of 31 December 2026.
  Its `jira init` then also needs the scopes for projects and boards, though Roj reads no board.
- jira-cli's report [789](https://github.com/ankitpokhrel/jira-cli/issues/789) says that basic sign-in fails with a password typed into Windows Credential Manager.
  A personal access token kept there failed too when it was tried.
  On Windows the token is therefore kept in the `_netrc` file of the person's own folder, as the [usage page](../usage.md#your-jira-tickets) says.
  jira-cli 1.7.0 for Windows reads it there for both kinds of sign-in; where Jira's address has a port, the line in the file needs it too.
- Both reads were tried with jira-cli 1.7.0, signed in to a Jira Data Center 10.3.24 of our own, on Linux, in Git Bash and in WSL.
  On Jira Cloud only public tickets were read; a signed-in Cloud account, and so "assigned to me" there, was not tried.
- jira-cli 1.8.0 was tried on Linux against a stand-in for both kinds of Jira, which asked for the scopes Atlassian documents.
  It makes the same two reads, with brackets around the sprint's query, and Roj prints the same.

## Traces to

PRD TUL-7; source N31.
