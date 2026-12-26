# ADR-0042: The voice listener uses cpal, sherpa-onnx, `say` and the user's own Claude Code

Status: written 19 December 2026; revised 26 December 2026 when the voice job moved to an Intel runner.
Where the speech-to-text model is fetched from is superseded by [ADR-0043](0043-speech-model-from-a-fixed-commit.md), which fetches it from a fixed Hugging Face commit; the rest stands.

## Context

`roj-voice` needs to hear a wake word, end a spoken request, turn speech into text, think and speak, on a Mac, with models that run on the machine (ADR-0020).

## Decision

| Need | Pick | Why |
|---|---|---|
| Microphone | `cpal` 0.18 | The common Rust audio crate; reads the default input as 16 kHz mono after a small resampler |
| Wake word, voice detection, speech to text | `sherpa-onnx` 2.0 | One library for all three: the zh-en 3M int8 keyword spotter, the Silero voice detector and Parakeet TDT 0.6B v2 int8 |
| Models | Fetched on first run with `curl`, checked against a pinned SHA-256, unpacked with `tar` | Both ship with macOS, so no TLS or archive crate is linked into the program; a wrong sum installs nothing |
| Speaking | The macOS `say` program and `afplay` | Built-in voices; a sentence at a time; the wake word stops the speech by killing the process |
| Thinking | One long-lived `claude -p --input-format stream-json --output-format stream-json`, `--permission-mode manual` and `--permission-prompt-tool stdio` | The user's own Claude Code and sign-in; never `--bare`, which ignores the plan sign-in; the listener touches no credential |
| Command line | `clap` 4, `serde_json`, `toml`, `sha2`, `hound` | Same picks as `roj` where one exists; `hound` reads WAV files for the replay checks |

`sherpa-onnx-sys` downloads its native archive while building, and its build-time crates (`ring`, `rustls-webpki`, `libbz2-rs-sys`, `ppmd-rust` and others) bring licences the root list does not allow.
`voice/deny.toml` allows each one only for the crate that needs it.

## Alternatives considered

`whisper-rs` and `vosk` (no open-vocabulary wake word in the same library); Piper or Kokoro voices (Piper needs a separate model download and Kokoro failed for lack of a lexicon; the macOS voices need neither); an API key instead of the user's sign-in (a second, metered bill).

## Consequences

The first run downloads about 520 MB of models.
The spotter reports no per-wake score, so the wake log records the time and the threshold that was met.
The permission protocol over `stdio` is the Claude Code SDK's; a change in it breaks the listener, which a live check on the Mac covers.
The voice workflow runs on GitHub's Intel Macs, for the reason in [ADR-0025](0025-testing-and-gate.md), so nothing automatic tests the listener on Apple silicon; the checks in `docs/voice.md` run there by hand.

## Traces to

PRD VOI-2, VOI-3; ADR-0020.
