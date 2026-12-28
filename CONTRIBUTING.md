# Contributing to fastfetch

Thank you for your interest in fastfetch. The fastfetch CLI and all modules are written in Rust and built with Cargo.

## Quick reference

| Task | Start here | Verify with |
|---|---|---|
| Build and run fastfetch | `src/main.rs`, `Cargo.toml` | `cargo run --release --locked -- --pipe -s os` |
| Run the test suite | `tests/`, unit tests under `src/` | `cargo test --locked` |
| Check lints | `Cargo.toml`, `rustfmt.toml` | `cargo clippy --all-targets --locked -- -D warnings` |
| Add a module | `src/modules/mod.rs`, `src/modules/` | `cargo test --locked && fastfetch -s <name> --format json` |
| Add an ASCII logo | `src/logo/<letter>/<name>.txt`, `src/logo_entries.rs` | `cargo run -- --logo <name> --pipe -s os` |
| Change formatting or JSON output | `src/format.rs`, `src/json.rs`, `src/render.rs`, `src/modules/` | Compare the affected module in text and `--format json` modes |

## Building

The Rust implementation requires Rust 1.88 or newer. It currently targets Linux.

```sh
cargo build --locked --release     # target/release/fastfetch
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

`./run.sh` is a convenience wrapper around `cargo run --release --locked -- "$@"`.

## Code map

```text
src/
├── main.rs           entry point and startup wiring
├── cli.rs            CLI parsing and help output
├── config.rs         JSONC config and preset parsing
├── instance.rs       shared runtime state
├── format.rs         shared value formatters (sizes, percentages, times, ...)
├── json.rs           JSON result serialization
├── render.rs         text and JSON output rendering
├── logo.rs           logo loading and line-cache logic
├── logo_entries.rs   built-in logo registry and embedded logo art
├── process.rs        child-process spawning and processing timeouts
├── dbus.rs           D-Bus helpers
├── settings.rs       GNOME/GSettings and dconf helpers
└── modules/          one file (or small submodule) per module
```

Most modules keep their option parsing, detection and rendering together in a single `src/modules/<name>.rs` file. Shared helpers live in top-level modules such as `format.rs`, `json.rs`, `util.rs`, `instance.rs` and `process.rs`. Platform-specific FFI helpers are kept in small, explicitly allowed submodules.

## Adding a module

1. Add the module implementation under `src/modules/`.
2. Register it in `src/modules/mod.rs` and add its help text/metadata files when needed.
3. Keep detection side effects safe: avoid panics, handle missing files and failed commands cleanly, and honor `general.processingTimeout` for child processes and D-Bus calls.
4. Add focused tests only where they protect real behavior. Do not write files in tests, and do not add tests solely to exercise trivial wrappers.
5. Verify with:

```sh
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
fastfetch -s <name> --format json
```

## Adding a logo

Built-in logo art is stored under `src/logo/<letter>/<name>.txt` and embedded through `src/logo_entries.rs`. Add the art file and register the entry in the generated logo table, then verify with:

```sh
cargo run -- --logo <name> --pipe -s os
cargo run -- --list-logos | grep -i <name>
```

## Code style

- Run `cargo fmt` and `cargo clippy --all-targets --locked -- -D warnings`.
- `unsafe` is denied by default. New FFI belongs in an explicitly quarantined submodule with a safety comment around each unsafe block.
- Prefer `Result`/`Option` and clear error strings over panics; `unwrap` and `expect` are denied by Clippy.
- Match existing module naming, formatting and comment style.

## Commit messages and changelog

Use conventional commit subjects where practical (for example `fix(datetime): ...` or `feat(logo): ...`). User-visible changes should be recorded under `# Unreleased` in `CHANGELOG.md`.

## Tests

Unit tests live next to the code they cover; integration and CLI contract tests live in `tests/`. Some parity tests compare against a reference fastfetch binary when one is available and skip otherwise.

## Pull requests

Before submitting a pull request:

```sh
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo run --release --locked -- --format json -s os:kernel:memory
```

Keep changes focused, describe the user-visible effect, and link related issues.
