# ADR-0040: One pasted line installs and sets up Roj

Status: written 20 December 2026 with `roj init`.

## Context

Installing Roj took about twelve steps by hand: the installer line, putting `roj` on the `PATH` of the shell, `roj starter`, `roj setup`, `roj doctor`, and one trust question for each of three collections.
`dist` 0.34's shell installer has no step to run after it, and a program cannot change the `PATH` of the shell that started it.

## Decision

The documented install is one line:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh && export PATH="$HOME/.local/bin:$PATH" && roj init
```

The line installs, puts `roj` on the `PATH` of the shell it runs in, and runs `roj init`.
`roj init` runs `roj setup` for the hosts found, the starter pack and `roj doctor`, asks one trust question for the three collections that need a yes, and ends with what only the person can do.
It is safe to repeat and refreshes the skill and crew files Roj wrote.
The generated installer is not edited and no wrapper script stands in for it.
`--yes` at the end of the line answers the trust question ahead of time; with no terminal every answer stays no.

## Alternatives considered

A wrapper script that downloads the installer and then runs `roj init`: one more file to release and trust, and it still cannot set the caller's `PATH`.
Editing the generated installer or a post-install hook: `dist` 0.34 has none, and the file is regenerated at each release.
Three trust questions, as `roj starter` asks: the person reads the same three summaries and answers the same way each time.
`--yes` in the documented line: it skips the summaries that the trust question exists to show.
Running `roj tool allow`, the Claude Duet steps or `infinitary-axi setup` inside init: each needs the person's own consent or account.

## Consequences

`roj init` reaches a computer only in a release; the line installs the latest.
Pasting the line twice is harmless.
A computer with no network ends with the starter pack left out and exit code 1, and `roj starter --yes` finishes it.
The documented line is run by `scripts/install-smoke.sh` against the local release files, so the line cannot drift from what works.

## Traces to

PRD DST-2, BLT-1; ADR-0024, ADR-0031, ADR-0033, ADR-0039.
