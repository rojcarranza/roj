# ADR-0041: A designed text view for people, beside unchanged agent lines and JSON

Status: written 20 December 2026; in effect once it merges.

## Context

The text and agent formats printed the same `key: value` lines, so a person at a terminal read output written for machines.
Long descriptions wrapped mid-word, internal flags showed, and the colour the tech spec promised for text was never built.
Agents and scripts read the agent lines and the JSON, and the `/roj` skill is written against them.

## Decision

The text format gets its own view, built by `View` in `roj-core` as styled lines, and drawn by the `roj` program, which alone knows the width and the colour.
`Report` gains `view()`, whose default shows `lines()` as they are, so a command moves to the view without touching the others.
Agent lines and JSON are not changed by a byte; a test pins them, and a transcript of the old and new program over the same commands has no difference.

The format rule: `--agent`, then `--format`, then `ROJ_FORMAT`; then standard output that is not a terminal gives agent; then a known agent marker (`AGENT`, `AI_AGENT`, `CLAUDECODE`, `CURSOR_AGENT`, `GEMINI_CLI`, `CODEX_SANDBOX`) gives agent; otherwise text.
The `/roj` and `call-roj` skills tell an agent to pass `--agent` in a real terminal, which covers hosts that set no marker.

The look: a one-line answer led by a mark, aligned rows with the usual values left out, descriptions cut to one line, one Next line; colour only on a terminal, off for `NO_COLOR`, `--no-color` and `TERM=dumb`, on for `CLICOLOR_FORCE=1`.
Text errors go to standard error as `error:` and `hint:`.
The terminal's width comes from `terminal_size`, brought in by clap's `wrap_help`, which also wraps `--help`; `ROJ_WIDTH` overrides it for tests.

## Alternatives considered

One format with colour added to the agent lines: it would change the bytes agents parse.
Names only in lists, or whole descriptions wrapped: the first hides what a skill does, the second makes `roj list` three screens long.
A text-rendering crate: the view is a few blocks, and `anstyle` and `unicode-width` were already in the lock file through clap.
Two crates are direct picks: `anstream`, for colour in a Windows console, and `jiff`, so a date counts calendar days in the reader's own time zone.
The tech spec's table gives each one's reason and way out.

## Consequences

Each command now has two printers, kept apart on purpose: the agent lines stay stable and the view may improve.
A person who relies on the old text lines passes `--agent`.
Every command has a view; the default that shows `lines()` stays only so a command added later does not have to ship one with its first version.
An agent that runs in a real terminal without a marker sees the view until its skill tells it to pass `--agent`.

## Traces to

ADR-0005; spec chapter 6.
