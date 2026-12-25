# ADR-0043: The listener's speech-to-text model comes from a fixed Hugging Face commit

Status: written 25 December 2026; supersedes where ADR-0042 fetches the speech-to-text model from.

## Context

ADR-0042 fetches all three models from sherpa-onnx's GitHub releases and checks each against a pinned SHA-256.
A release file there is replaced under the same name whenever sherpa-onnx exports the model again.
On 24 December 2026 it exported Parakeet TDT 0.6B v2 int8 again: the decoder and joiner came out the same, the encoder did not, and the archive's sum changed.
From then on every first run refused the archive, as the pinned sum is meant to, and no new install could start.

The same export job pushes the model's files to a Hugging Face repository as a new commit, and a commit there never changes.
The files of the 24 December archive match that day's commit byte for byte, so the commit before it holds the files the sum was first pinned from and the listener was measured with.

## Decision

The speech-to-text model is fetched file by file (encoder, decoder, joiner and tokens) from `csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8` at commit `84b478d5`, each file checked against its own pinned SHA-256.
The files land in a staging folder that is renamed into place once every file passes.
A probe test fetches every pinned model and fails when one no longer matches; the voice gate runs it when `voice/` changes and every night.
The wake spotter and the voice detector stay on sherpa-onnx's releases: neither has a Hugging Face copy, and the nightly probe shows when one is replaced.

## Alternatives considered

Pinning the new archive's sum: a one-line change, but it takes an encoder nobody has measured, and the next export breaks every first run again.
Pinning the Hugging Face branch `main`: follows each export, which is what the pin is there to stop.

## Consequences

The first run downloads about 700 MB instead of about 520 MB, since the files come uncompressed.
The first run reaches a second host, `huggingface.co`.
A new model version is a deliberate change: a new commit and new sums.

## Traces to

ADR-0042.
