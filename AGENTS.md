# roj - instructions for agents
Roj is a command-line companion that helps AI coding agents find, load and keep track of the skills they use.
It is written in Rust and calls no model itself.
## Layout
- No code yet.
## Run and test
- Not yet: no code or build files exist.
- Fill in how to run it, test it and run the quick check once the Rust project is added.
<!-- baseline:start v2 - kept current by baseline -->
## Working rules
- Find or create the issue first. Name the branch `<type>/<short-topic>`.
- Run the quick check, then push once through the gate: `no-mistakes axi run --intent-file <file> --skip pr,document,ci,test,intent,review,push`, then `git push origin <branch>`.
- Secrets live in Infisical. Never commit one or put one on a command line.
- No code file over 1,000 lines.
- Keep the README and documents current in the same pull request.
- Read VISION.md before judging what is worth building, once it exists.
- Write and fix tests by the test rules in `~/.baseline/rules/test-rules.md`.
<!-- baseline:end -->
## Project rules
None yet.
## Maintaining this file
Keep it for what almost every session here needs.
Do not repeat the code or the personal rule file.
Prefer pruning to adding.
