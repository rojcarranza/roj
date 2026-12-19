# Voice: the roj-voice listener

`roj-voice` is a hands-free listener for a Mac.
Say the wake phrase, speak a request, and your own Claude Code answers aloud.
It is a separate program in its own Cargo workspace (`voice/`); `roj` itself has no voice and starts no model.
At work, voice stays dictation into Copilot Chat.
The design is in [architecture chapter 12](architecture.md#12-voice), with the reasons in [ADR-0020](adr/0020-voice-designed-now-built-later.md) and [ADR-0038](adr/0038-voice-listener-libraries.md).

## What you need

- A Mac with Apple silicon, Rust (pinned in `rust-toolchain.toml`) and an internet connection for the first build and the first run.
- Claude Code (`claude`) installed and signed in as you. `roj-voice` starts that program; it never uses `--bare`, never reads a credential file and never asks for a key.
- `roj` installed and `roj setup` run, so `/roj` exists in Claude Code.

## Install

```sh
cd voice
cargo build --release
cp target/release/roj-voice ~/.local/bin/
roj-voice            # first run: fetches about 520 MB of models, then listens; stop it with Ctrl-C
roj-voice install    # start at every login (stop a running listener first)
roj-voice stop       # stop it and remove the login item
```

The build downloads the speech library's native archive (`sherpa-onnx-sys`), so the first build needs the network.
Models are fetched once into `~/Library/Application Support/roj-voice/models` and each file is checked against a pinned SHA-256 sum; a wrong sum installs nothing.
The login item gets its own microphone permission for `roj-voice`, because the program carries an `Info.plist`. A run started from a terminal is attributed to that terminal app, which macOS asks instead.
No audio is kept.

## Use

1. Say **First Mate**. A chime means it heard you; speech that is still playing stops.
2. Speak your request. It ends after 0.8 seconds of silence, or at 30 seconds. The silence clock and the 4 second wait for a first word start at the chime, so you may pause for it. The transcript still begins 0.1 seconds before the phrase's first sound and reaches Claude Code with the wake phrase, which it is told to ignore: the spotter decides about half a second after the phrase ends, and cutting at its guess lost the first words of the request. A wake followed by silence sends nothing. A command spoken entirely within that half second is not heard as a request; say it again after the chime.
3. The words go to one long-lived `claude -p` conversation started with `ROJ_HOST=voice`, so a run of `/roj` leaves a journal line with host `voice`. The first sentence of the answer is spoken as it arrives.
4. When Claude Code wants to use a tool, `roj-voice` asks aloud ("May I use ...? Say yes or no.") and listens. Anything but a clear yes, silence included, is no. Typing `yes` in the terminal works too.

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
- `~/Library/Application Support/roj-voice/roj-voice.log`: what the login item prints, including each transcript, answer and permission request with its full tool input. Delete it when you like; no audio is ever kept.
- `~/Library/Application Support/roj-voice/models`: the fetched models.

## Checks

The gate for `voice/` is `.github/workflows/voice.yml` on a Mac, and by hand from the repository root:

```sh
cd voice
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
cargo deny check
```

Live checks need audio and a signed-in Claude Code, so they run on a Mac by hand.
`roj-voice replay clips/*.wav --transcribe` feeds 16 kHz mono WAV files through the same wake, capture, end-of-turn and speech-to-text path as the listener, in 100 ms chunks, and prints one JSON line per file.

### Results

Replay of 40 synthetic "First mate, ..." clips (one voice model, 0.7 s of lead-in): the spotter woke on 33 of them, 27 sent a request that began with the wake phrase, and 6 were spoken so close to the phrase that they ended before the spotter decided and sent nothing, as the timer rule says. With a 1.2 second pause after the phrase, the two of four clips that woke (voices of the Mac's own speech synthesiser) both sent the whole request.
The plan's full replay (259 clips, 130 mention sentences, 21.25 hours of LibriSpeech), the speech-to-text check on 120 clips, a spoken `/roj` leaving a journal line with host `voice`, a silent permission prompt being refused and the end-of-speech to first-word time are recorded here when they have been run; none is recorded yet.
