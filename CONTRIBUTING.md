# Contributing

This repo is Rust only for product logic. Shell is glue (the installer); the two Hermes plugin
files are thin JavaScript iframes by design (no group logic there). Zero external crates is a
feature: `Cargo.toml` has no `[dependencies]` and the tree builds offline.

## Prerequisites

- Rust stable (`rustup`), with `clippy` and `rustfmt`.
- Node.js for `node --check` on the plugin scripts.
- For end-to-end runs: the `lobby` binary from
  [lobby-multiplayer-rs](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs) with the
  `group` subcommand on `PATH` (or `--lobby-bin`).
- Android SDK + NDK + adb for the companion app (`powerkit-android` repo).

## Local gates

Run these before every commit; CI runs the same checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS='-D warnings' cargo doc --no-deps --document-private-items
cargo build --release --locked --bin lobby-hub
sh -n install.sh
node --input-type=module --check < hermes/desktop/plugin.js
node --check hermes/dashboard/dist/index.js
```

`cargo deny check` is optional locally (`deny.toml` is in the repo; CI runs it) and has nothing
external to clear while the crate stays dependency-free.

## Tests

- Unit tests live beside the modules (`src/json.rs`, `src/validate.rs`, `src/lobby.rs`,
  `src/extract.rs`, `src/receipts.rs`, `src/server.rs`): JSON parsing/escaping, limits, profile
  names, exact argv construction, `effort_plan`/`selected`/`chair` summarising, UTC formatting,
  HTML/script escaping.
- Integration tests (`tests/hub_it.rs`) spawn the real `lobby-hub` binary on `127.0.0.1:0`,
  talk over TCP and use executable fake `lobby` shell scripts in temp directories. They assert:
  `/health` + page without `lobby group`, exact argv (including shell metacharacters never
  executed), `GET /api/group`, validation statuses and messages, 413 body cap, token gate
  (header/query/Bearer), receipts listing/escaping/newest-5, timeout kill (504), non-zero exit
  (502), non-JSON stdout fallback, CORS preflight and 404.
- Fixtures write under `std::env::temp_dir()` and pick a free port (`--port 0`). Clean up temp
  directories in `Drop`.

When you add a new route or validation rule, add a unit test for the parser and an integration
test for the HTTP surface. Quote measured command output in PRs; never predicted numbers.

## Rules that must not weaken

- `lobby` is always run with `Command::new(bin).args(...)`; never introduce a shell, never
  interpolate the question into a command string.
- Keep the limits: question 4000 chars, users 1..64, max_profiles 1..32, profile names
  `^[a-z0-9_-]+$`, effort whitelist, body 16 KiB, JSON depth 64, error text cap 2000 chars.
- Keep the CSP (`default-src 'self'`, no external loads), `Cache-Control: no-store`, and
  `textContent`/HTML-escaping for all model and receipt text.
- Keep plugin files thin: navigation and iframes only; no group logic or fetch code in them.
- `install.sh`: replace the binary atomically (`cp` to `.new`, `chmod`, `mv -f`); the service
  `ExecStart` uses `%h/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790` for the default prefix.
- `install.sh` installs plugins under `$HOME/.hermes` (override with `HERMES_PLUGIN_HOME`), not
  under `$HERMES_HOME` when that env var points at a profile directory.
- Do not log questions, bodies, headers or the token.

## Making a change

1. Read [ARCHITECTURE.md](ARCHITECTURE.md) and the relevant module.
2. Add/adjust tests with the change.
3. Update `docs/MANUAL.md` / `README.md` if behaviour or flags change, and add a `CHANGELOG.md`
   bullet under Unreleased.
4. For API-shape changes, keep `src/extract.rs` tolerant of both the current and previous lobby
   JSON keys.

## Commit and PR style

- One focused change per commit. Conventional prefix (`feat:`, `fix:`, `docs:`, `ci:`) or a
  short `lobby-hub:` style; explain what changed and what was run.
- CI (`.github/workflows/ci.yml`) must be green: format, clippy `-D warnings`, tests, rustdoc
  `-D warnings`, release build, `sh -n`, plugin `node --check`, and `cargo deny`.
- Release tags are `v<Cargo.toml version>`; `.github/workflows/release.yml` refuses a tag that
  disagrees with the crate version, builds on Ubuntu 22.04 and publishes
  `lobby-hub-v<version>-x86_64-linux` plus `SHA256SUMS.txt`.
- Never delete files; pruned material goes to `attic/`.
