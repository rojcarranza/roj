# Version 1.4.0

## New

- With Rust, `cargo install roj && roj init` installs Roj from crates.io.
  The pasted install line stays the main way, and needs no Rust.
  See [With cargo](https://github.com/rojcarranza/roj/blob/v1.4.0/docs/install.md#with-cargo), which also says how to switch without keeping two copies.
- `/roj` can search your own Markdown files, a Git clone included, for a section that fits a problem, on your computer, and asks before it uses the fix.
  See [Your own documentation](https://github.com/rojcarranza/roj/blob/v1.4.0/docs/usage.md#your-own-documentation).
- Your AI can write a search line for each page, with the words people type for it, so that the page is found more often.
- `roj wiki update` copies one Confluence space into a private repository of yours, without restricted pages, their authors' names or pages in which `gitleaks` finds a secret, and `/roj` searches the copy before the live wiki.
  See [A copy of your Confluence space](https://github.com/rojcarranza/roj/blob/v1.4.0/docs/usage.md#a-copy-of-your-confluence-space).

After updating Roj by any way other than the install line, run `roj setup`, so that the `/roj` skill knows the new searches.

## Fixed

- A step the plan marks as acting outside asks for your yes before it starts, also when its tool was registered without `--outside`.
- A wiki search that has ended stays ended, and its outcome is not lost.
- A run's words are no longer written into another profile's journal, or into another project's shared journal.
- A command that was killed or failed no longer loses an edited skill it had set aside: recovery puts it back.

# Version 1.3.0

## New

- `/roj` can search your own wiki for a known fix before it works on a problem.
  Name a search tool, such as `confluence-cli`, in `roj.toml`; the plan then starts with that search, asks before it searches, shows the page it found and asks before it uses the fix.
  See [Your wiki, searched first](https://github.com/rojcarranza/roj/blob/v1.3.0/docs/usage.md#your-wiki-searched-first).

After updating Roj by any way other than the install line, run `roj setup`, so that the `/roj` skill knows how to search.

## Fixed

- On Windows, Roj starts a tool that npm installed, such as `confluence-cli`, instead of the shell script npm puts beside it.
- A source you registered as `owner/repo` is fetched from GitHub in every folder, also one that holds a folder of that name.
- `roj add`, `roj update` and `roj outdated` end on a local shallow clone served with Git's protocol 0, instead of starting Git without end.
- A run is counted under the app that asked for it, such as OpenCode or Codex.
- Chats in Claude Desktop are recorded under `no-project`, not under a project named after the app's install folder.
- The commands that `roj doctor`, `roj tool allow`, `roj run` and `roj update` print to register a source again keep its address, ref, scope and follow.

# Version 1.2.0

## New

- Naming a registered skill runs that skill alone: `/roj verify-code` loads it with no playbook around it.
- `roj add <source> --follow` keeps a repository of your skills current: `/roj` takes its new commits as it routes, new and changed scripts included, and `roj update --undo` takes the last ones back.
  Follow only a repository you trust to run scripts on your computer.
- `roj route --refresh` updates the sources you follow before it answers, within five seconds; plain `roj route` still works offline.

After updating Roj by any way other than the install line, run `roj setup`, so that the `/roj` skill uses the new route.

## Fixed

- In Git Bash on Windows, an ask that starts with a slash, such as `/new-project`, reaches Roj as you typed it.
- A playbook step takes the starter pack's skill for its job before Roj guesses from the skills' text, so the plan step of the idea, feature and refactor playbooks names `superpowers/writing-plans`, which writes the plan.
  A `[prefer]` line, or a skill named like the job, still comes first.
- The review playbook's checks step runs your project's own checks and no longer loads a documentation skill.
- `roj add`, `roj update` and `roj outdated` work on a local folder that was cloned with `--depth`.
- `roj outdated` ends, instead of starting Git without end, for a source added by the `file://` or `ssh://` address of such a clone.
- `roj add` of a collection that is registered in part, as `roj starter` leaves some, brings the rest of its skills.
- `/roj` no longer sends words to Infinitary's first mate that `/firstmate` already sent in the same chat.
- `roj forget --before` and `roj history --since` refuse a date that does not exist, and a mistyped date no longer deletes every run.
- Text from a repository can no longer retitle your terminal, rewrite a line or hide characters: Roj writes such characters out.
- A command whose output is cut off by its reader ends normally, and a question Roj cannot show counts as a no.
- An argument that is not valid Unicode gives a usage error.
- Roj's own files are flushed to disk as they are saved, so a power cut leaves none of them empty or cut short.

# Version 1.1.0

## New

- `roj init` sets a computer up in one run, and the documented install is one pasted line that ends with it.
- `roj add --adopt` keeps a skill folder you already edited and records it against the nearest stored copy.
- `roj note`, `roj learn` and `roj advise` keep and use your own notes.
- Claude Duet can reach Roj through a Claude Code session on your computer.
- Every command has a readable view in a terminal, and fetching shows progress.

## Fixed

- `roj run` executes only the allowed version of a tool.
- Handoffs are recorded even after the app quits.
- `roj check` no longer marks a step with no checks as done.
- A skill's licence is read from the licence file nearest its folder.
- Usage errors in agent and JSON output name the missing arguments.
- The uninstall steps also remove the start-up lines the installer added.
- Stopped or concurrent commands no longer lose registry, ledger, sync or setup changes.

## Review skills compared

The starter pack's review pick rests on [a comparison of two review skills](https://github.com/rojcarranza/roj/blob/v1.1.0/docs/review-comparison.md).
