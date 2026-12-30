# ADR-0055: Roj upgrades itself when you run `roj upgrade`

Status: written 30 December 2026; in effect once it merges.
It changes the rule "Roj installs and updates no program" to "no program but itself, and only when you run `roj upgrade`", and leaves [ADR-0040](0040-one-line-install.md) as the way to install.

## Context

Nothing in Roj said that a newer release was out, and the only way to update was the install line, which a person had to look up ([#269](https://github.com/rojcarranza/roj/issues/269)).
That line ends in `roj init`, which brings back starter skills the person removed.
On Windows the installer copies over `roj.exe`, which Windows refuses while a Roj runs, such as a `roj mcp` that an editor keeps open.

## Decision

- **`roj upgrade`, with no options**, looks up the newest release, and changes nothing when it is not newer.
  Nothing else in Roj looks for a release or asks for an upgrade.
- **The version comes from the release's own `dist-manifest.json`**, at `releases/latest/download/`, which also names each system's file and its SHA-256.
  GitHub's API would allow one network address 60 calls an hour, which a company's shared address can use up.
- **Only the installer's copy is replaced**: the one whose folder the installer's `roj-receipt.json` names.
  cargo counts the programs it installed, so its copy gets `cargo install roj && roj setup`, and any other copy gets the install line.
  Both are refused with nothing changed.
- **`curl` and `tar` do the download and the unpacking**, as they do for the installer, and Roj compares the SHA-256 itself.
  No library is added.
- **The new program runs before it takes the old one's place.**
  It is unpacked in a folder beside the old one, written to disk and started with `--version`.
  Then one rename puts it in place.
- **On Windows the running program is renamed first**, to `roj-<version>.old`, because Windows lets a running program be renamed but not replaced.
  If the second rename fails, the first is taken back.
  The name does not end in `.exe`, so no shell finds it as a command, and the next upgrade removes it.
- **The new program then runs `roj setup`, not `roj init`**, so skill files are refreshed and removed starter skills stay removed.
  It writes the `/roj` skill for every agent it finds, as it does after the install line.
  If that fails the new program stays, and the output says to run `roj setup`.
- **`ROJ_INSTALLER_GITHUB_BASE_URL` names another place for the releases**, as it does for the installer.
  Tests and a try-out before a release use it with a folder.

The rule: until the swap is done the old Roj is in its place and runs; after it, the new one does.
A test ends the program at every step and starts what it finds, for a new program that works and for one that does not start.
Between the two renames on Windows no program has the name `roj.exe`, and there the test starts the old one under its `.old` name.

## Alternatives considered

- Running the install line again from Roj: it copies the new program over the old one before anything has shown that it starts, it fails on Windows while a Roj runs, and it brings back removed starter skills.
- The updater that `dist` can install beside the program (`roj-update`): a second program to release and trust, which asks GitHub's API and starts the same installer.
- A library that updates programs: it brings an HTTP client, and it replaces the program without trying the new one.
- Upgrading the cargo copy too: cargo would go on counting the old version, and build it again.
- A notice in `/roj` that a release is out: it would need the network in a command that promises to need none.

## Consequences

- Versions up to 0.2.0 have no `roj upgrade`, so they are updated with the install line once more.
- If a Windows computer loses power between the two renames, `roj.exe` is missing until the person renames the `.old` file back or runs the install line.
- The SHA-256 comes from the same release as the file: it catches a damaged download, not a release put out by someone else.
- The receipt keeps the version the installer wrote, which nothing reads.
- `curl` uses the proxy the shell names; a network that refuses GitHub's downloads refuses this one as it refuses the install line.
- There is no way to choose a version or to go back to an older one.

## Traces to

PRD DST-8.
