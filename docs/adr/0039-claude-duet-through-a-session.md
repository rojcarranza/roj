# ADR-0039: Claude Duet reaches Roj through a session, not a public address

Status: written 17 December 2026 with the Claude Duet build.

## Context

The user wants to ask Claude Duet to call Roj and have a task appear in Infinitary.
Duet runs in Anthropic's cloud with the account's skills and connectors, and has no terminal and no hooks.
A custom connector is reached from Anthropic's cloud, so its server must be public.
Duet can message a Claude Code session, including one on the user's computer.

## Decision

Duet messages the user's own Claude Code session named `roj` on the computer where the first mate lives, and `/roj` there runs the handoff of ADR-0019.
`roj setup --host claude-duet` writes the account skill `call-roj` into a folder the user names; the user uploads it.
That file is the one copy in Roj's Claude plugin marketplace (see Update below), which is the usual way to add it.
`roj mcp` stays local and keeps refusing tools that act outside the machine.
The user's yes to Roj's plan is given in Duet and passed back; Roj still always waits before a handoff.

## Alternatives considered

A public connector to `roj mcp`: it needs a web transport, a sign-in, a public address to the computer and Roj running `infinitary-axi` with nowhere to take a yes.
Duet's desktop app clicking through Infinitary: beta computer use that skips Roj and leaves no handoff record.
A skill alone: it runs in Duet's cloud and cannot reach the computer.
One yes on Duet's own card: it needs an exception to the rule that Roj waits.

## Consequences

The computer must be awake with Infinitary open and the session running; with the Claude Desktop route, Claude Desktop must be open too, so a session that runs with Desktop closed is given up.
Roj hears the user's yes only through Duet and cannot tell it from Duet's own words; the skill and Duet's permission prompt are the guards.
The journal names the host `claude-duet` only when `roj handoff record` is given it; `/roj` gives the host it runs in.
ADR-0032's host entries gain a third kind, and ADR-0003's one listed skill holds for hosts that read folders on the computer.
No call from Duet through this skill has been made; the user's first one is its proof.

## Update, 20 December 2026: the skill comes from a marketplace

Roj's public repository is a Claude plugin marketplace named `roj` with one plugin, `call-roj` (source `plugins/call-roj`), which holds the one copy of the skill that `roj setup` embeds.
The user adds the marketplace on claude.ai once (a Claude Code install stays on that computer and does not reach Duet) and later versions arrive by themselves; `roj setup --host claude-duet --dir` stays as the offline way.
The `roj` skill never enters the plugin.
Skills and plugins on the account also sync into signed-in Claude Code sessions, so `call-roj` tells a session that can run commands to use `/roj` and stop.
The session is a Code session named `roj` in Claude Desktop, with Settings, Code, Remote Control set to Continue and start new sessions, instead of `claude --remote-control roj` after every restart.
The plugin sets no version, so each commit to the repository is a new version.

## Update, 27 December 2026: setup embeds a copy

A crate's package holds only files inside the crate, so `roj setup` embeds `crates/roj-core/embedded/call-roj.md`, a copy of the plugin's skill.
The plugin keeps its folder, because the marketplace names that path, and stays the one to edit; a test fails when the two differ.

## Traces to

PRD INF-1, HST-2; ADR-0019; ADR-0023.
