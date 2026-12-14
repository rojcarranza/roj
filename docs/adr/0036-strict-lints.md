# ADR-0036: Strict lints, set once for the whole workspace

Status: written 13 December 2026 with the strict-lints refactor.

## Context

The gate already runs `cargo clippy` with `-D warnings`, but only on clippy's default lints.
Nothing said who may print, whether `unwrap` is allowed, or how long a function may grow, so each file settled it alone.
`remove` ran to about 250 lines and `add` to about 236.
Two crates share one workspace, so one table can govern both.

## Decision

- The root `Cargo.toml` holds `[workspace.lints]`; both crates opt in with `[lints] workspace = true`.
- Rust: `unsafe_code = "forbid"`; `unreachable_pub = "warn"`.
- Clippy: `pedantic = "warn"` at priority -1, with `must_use_candidate`, `missing_errors_doc` and `missing_panics_doc` allowed, the same short allow list `uv` and `ruff` use.
- Clippy, one lint each, all `warn`: `print_stdout`, `print_stderr`, `dbg_macro`, `todo`, `unwrap_used`, `expect_used`, and `mod_module_files`, which keeps modules as `name.rs` beside `name/` (the Rust Book's style).
- `clippy.toml` sets `allow-unwrap-in-tests`, `allow-expect-in-tests` and `allow-print-in-tests`.
  Fixture helpers in `tests/` are not test functions, so a test file that has them carries one crate-level allow with its reason.
- Only `crates/roj` prints.
  Its three printing functions carry an `#[allow]` for the print lints they use (`print_stdout`, `print_stderr`, or both).
  `roj-core` returns typed results and never prints.
- A local `#[allow]` carries a one-line reason beside it.
- Functions stay under clippy's 100-line limit (`too_many_lines`) by naming their steps: resolve, check, apply with rollback, report.
  The rollback state of `remove` and `update` is one `Rollback` value that a failed step undoes.
- Exit codes are `u8` from the start, so no cast narrows them.
- Io errors name the path they were about: `roj-core` reads and writes files through `atomic_file`, which has no `From<std::io::Error>`, so an unnamed io error does not compile.

## Alternatives considered

A hand-picked list of lints, as `jj` and `codex` keep: fewer findings to fix at first, but each new lint is a decision someone must remember to make.
Pedantic with a short allow list gives the same coverage by default and shows every exception in one place.
`name/mod.rs`, as Cargo uses: it groups a module's files in one folder, but every tab is called `mod.rs`.
Denying the lints instead of warning: the gate already turns warnings into failures, so `warn` keeps the editor's squiggle and the gate's fail.

## Consequences

Every new warning fails the gate, so a pedantic complaint on new code is fixed or allowed in place with its reason.
Pedantic changes between Rust releases; the pinned toolchain keeps the set stable until the pin moves.
`unreachable_pub` only reports in a crate whose modules are private; `roj-core` modules are still `pub`, so the lint has no say there until the command-folders part narrows them.

## Traces to

ADR-0025; ADR-0027; ADR-0028.
