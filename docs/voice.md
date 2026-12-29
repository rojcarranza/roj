# Voice: the roj-voice listener

`roj-voice` is a hands-free listener for a Mac.
Say the wake phrase, speak a request, and your own Claude Code answers aloud.
It is a separate program in its own Cargo workspace (`voice/`); `roj` itself has no voice and starts no model.
At work, voice stays dictation into Copilot Chat.
The design is in [architecture chapter 12](ARCHITECTURE.md#12-voice), with the reasons in [ADR-0020](adr/0020-voice-designed-now-built-later.md) and [ADR-0042](adr/0042-voice-listener-libraries.md).

## What you need

- A Mac with Apple silicon, Rust (pinned in `rust-toolchain.toml`) and an internet connection for the first build and the first run.
- Claude Code (`claude`) installed and signed in as you. `roj-voice` starts that program; it never uses `--bare`, never reads a credential file and never asks for a key.
- `roj` installed and `roj setup` run, so `/roj` exists in Claude Code.

## Install

```sh
cd voice
cargo build --release
cp target/release/roj-voice ~/.local/bin/
roj-voice            # first run: fetches about 700 MB of models, then listens; stop it with Ctrl-C
roj-voice install    # start at every login (stop a running listener first)
                     # the login item keeps this shell's PATH so it finds claude and roj; run it again after moving either
roj-voice stop       # stop it and remove the login item
```

The build downloads the speech library's native archive (`sherpa-onnx-sys`), so the first build needs the network.
Models are fetched once into `~/Library/Application Support/roj-voice/models` and each file is checked against a pinned SHA-256 sum; a wrong sum installs nothing.
The wake spotter and the voice detector come from sherpa-onnx's releases; the speech-to-text files come one by one from a fixed Hugging Face commit, because sherpa-onnx replaces a release file under the same name when it exports a model again ([ADR-0043](adr/0043-speech-model-from-a-fixed-commit.md)).
The login item gets its own microphone permission for `roj-voice`, because the program carries an `Info.plist`.
A run started from a terminal is attributed to that terminal app, which macOS asks instead.
No audio is kept.

## Use

1. Say **First Mate**.
   A chime means it heard you; speech that is still playing stops.
2. Speak your request.
   It ends after 0.8 seconds of silence, or at 30 seconds.
   The silence clock and the 4 second wait for a first word start at the chime, so you may pause for it.
   The transcript still begins 0.1 seconds before the phrase's first sound and reaches Claude Code with the wake phrase, which it is told to ignore: the spotter decides about half a second after the phrase ends, and cutting at its guess lost the first words of the request.
   A wake followed by silence sends nothing.
   A command spoken entirely within that half second is not heard as a request; say it again after the chime.
3. The words go to one long-lived `claude -p` conversation started with `ROJ_HOST=voice`, so a run of `/roj` leaves a journal line with host `voice`.
   The first sentence of the answer is spoken as it arrives.
4. When Claude Code wants to use a tool that your own Claude Code settings do not already allow (read-only commands such as `echo` run without a question), `roj-voice` asks.
   `roj-voice` starts Claude Code with `roj route`, `roj load` and `roj done` already allowed (never `roj run` or `roj ledger`), so a spoken `/roj` that picks one skill routes and journals from the login item (a run that changes the project also needs `roj check`, and a playbook run `roj ledger` too, which need a typed yes, so both need a terminal); `roj done` also pushes your journal to your own sync repository when your profile syncs, so any voice that wakes the listener can cause that push without a typed yes; Claude Code still asks about anything chained to them.
   `roj route --refresh` also fetches the sources your computer follows and writes their new and changed scripts, so any voice that wakes the listener can cause that without a typed yes; running a script still asks.
   For a tool that only touches your files (Read, Glob, Grep, LS, Edit, Write) it asks aloud whether it may use the tool, asks for yes or no, and listens; anything but a clear yes, silence included, is no.
   An Edit or Write of a place that later lets something act beyond your files (`.claude` and `~/.claude.json`, `.ssh`, `.git`, Git's user settings `~/.gitconfig` and `~/.config/git`, `LaunchAgents`, `LaunchDaemons`, `fish` config, or a shell start or logout file such as `.zshrc` or `.zlogout`, whatever the letter case, and with letters such as `ſ`, `ß` or `ﬁ` that the Mac reads as `s`, `ss` or `fi`) is treated like the next kind; the list can miss a place.
   For every other tool (a shell, the network, an outside service) a spoken yes is never taken, because any voice in the room could say it: it asks aloud, then waits for you to type `yes` in the terminal, and a login item with no terminal refuses it.

Run in a terminal, `roj-voice` also takes typed lines into the same conversation and prints the replies.

## Settings

`~/.config/roj-voice/config.toml`; every key is optional and a mistyped key is an error.

```toml
work_dir = "/Users/you"        # where Claude Code works; your home folder by default
voice = "Samantha"             # a macOS voice for `say -v`; the system voice by default
silence_secs = 0.8
max_request_secs = 30
chime = true
claude = "claude"

[wake]
phrase = "First Mate"          # "Hey First Mate" is also known; any other phrase needs phones
# phones = "F ER1 S T M EY1 T" # the sounds, in the spotter's phone set
threshold = 0.3
boost = 1.0
```

The wake log, `~/Library/Application Support/roj-voice/wake.log`, holds one line per wake: the time and the threshold that was met.
The spotter reports no score per wake, so there is none to log.

## Choosing the wake word

Results from the plan on the zh-en spotter at threshold 0.3: 259 synthetic voices, 130 sentences that mention a first mate, and 21.25 hours of LibriSpeech.

| Phrase | Wakes (quiet) | Wakes (second talker) | False wakes | Wakes on mention sentences |
|---|---|---|---|---|
| First Mate | 87% | 56% | 5 in 21.25 h | 61% |
| Hey First Mate | 78% | 49% | 0 | 0% |

Talking about "the first mate" aloud near the Mac can wake the default phrase; Infinitary, the app that runs the author's coding agents, also calls its desktop assistant the first mate.
Set `phrase = "Hey First Mate"` to avoid that at the cost of fewer wakes.

## Files

- `~/Library/Application Support/roj-voice/wake.log`: one line per wake, time and threshold.
- `~/Library/Application Support/roj-voice/roj-voice.log`: what the login item prints, including each transcript, answer and permission request with its full tool input.
  Delete it when you like; no audio is ever kept.
- `~/Library/Application Support/roj-voice/models`: the fetched models.

## Checks

The gate for `voice/` is `.github/workflows/voice.yml` on an Intel Mac, and by hand from the repository root:

```sh
cd voice
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
cargo deny check
```

`cargo nextest run --workspace --locked --run-ignored only` fetches every pinned model, about 700 MB, into a scratch folder and fails when one no longer matches its sum.
It needs the network, so the gate runs it when `voice/` changes and every night, when a model replaced upstream would otherwise go unseen until a fresh install.

Live checks need audio and a signed-in Claude Code, so they run on a Mac by hand.
`roj-voice replay clips/*.wav --transcribe` feeds 16 kHz mono WAV files through the same wake, capture, end-of-turn and speech-to-text path as the listener, in 100 ms chunks, and prints one JSON line per file.

### Results

Measured on the Apple silicon Mac that built it, with the release binary and `roj-voice replay`, on synthetic Piper voices regenerated with the plan's clip script.
The plan's own audio was not kept and Piper output differs from run to run, so the counts below are compared with the plan's by method, not clip for clip.

| Check | Plan | roj-voice |
|---|---|---|
| First Mate wakes, 259 clips | 87% | 230 of 259 (88.8%) |
| Hey First Mate wakes, 259 clips | 78% | 199 of 259 (76.8%) |
| Wakes on 130 sentences that mention a first mate | 61% | 72 of 130 (55.4%) |
| False wakes in 21.25 h of LibriSpeech (11,126 files) | 5 | 4 |

- The plan's Python reference spotter, run at threshold 0.3 on the same regenerated clips, wakes on exactly the same 230 and 72 clips, so the 5.6 point shortfall on mentions comes from the regenerated audio, not from roj-voice.
  Fewer wakes on mentions means fewer accidental wakes.
- Speech to text: with a 1 second pause after the phrase, 117 of 120 clips woke, all 117 transcripts start with "First", and the first two command words were right in 107 of the 117; the misses are Parakeet mishearings such as "Tech the build".
  Of the 230 one-breath clips that woke, 25 were spoken so close to the phrase that they ended before the spotter decided and sent nothing, as Use step 2 says.
- Microphone front end: 60 replay-proven clips resampled to 48 kHz, with and without added hiss, run through re-implementations in Python of the old linear-interpolation converter (in 512-frame chunks) and of the filtered one (a whole-file mean over each window, which the Rust tests show equals the chunked result), then replayed woke 53 and 52 of 60 clean, 51 and 51 with light hiss, 44 and 47 with heavy hiss.
  So the converter does not explain the live attempts (about one wake in 30 plays through a speaker in a noisy room); the cause is unresolved and the spoken checks remain unrun.
- Cost, over 533 seconds of audio: the spotter and voice detector took about 0.022 CPU-seconds per second of audio; Parakeet about 0.25, with 1.3 GB of peak memory.
- Claude Code, live with a signed-in session: streamed text arrived (the first prompt in 2.5 seconds), a tool request raised a permission prompt, an allow reply without `updatedInput` was accepted, a silent answer was refused, and a follow-up question was answered from the first turn.
  Read-only commands such as `echo` ran without a prompt.

- Claude Code, live with the pre-allowed rules and typed lines: `roj route` ran without a question, a shell command stayed pending until a typed `yes`, and an Edit met with silence was refused and left the file unchanged.
- Login item: `roj-voice install` started the process; 80 seconds later it was still running, with Claude Code not started and its log empty, which fits waiting at its own microphone prompt.

Not replayed: the plan's second-talker mix, and Hey First Mate on the mention sentences and LibriSpeech.
Not yet run, because macOS only opens the microphone after a permission click on the Mac itself: a spoken `/roj` leaving a journal line with host `voice`, a spoken yes to a permission prompt, the login item refusing a tool that needs a typed yes, a typed and a spoken line in one conversation, the wake interrupt, and the end-of-speech to first-word time.
