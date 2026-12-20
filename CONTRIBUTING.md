# Contributing

This repo is Rust only for product logic. Shell is glue (the installer); the two Hermes plugin
files are thin JavaScript iframes by design (no group logic there). Zero external crates is a
feature: `Cargo.toml` has no `[dependencies]` and the tree builds offline.

## Prerequisites

- Rust stable (`rustup`), with `clippy` and `rustfmt`.
- Node.js for `node --check` on the plugin scripts.
- For end-to-end runs: the `lobby` binary from
  [lobby-multiplayer-rs](https://github.com/Lobotomy-Labs/lobby-multiplayer-rs) with the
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


## Community contribution path — built by community, for community

**Built by community, for community.** Anyone can push a change: you do not need write access to
the repo. The path is always **fork → branch → pull request**.

```sh
# 1. fork on GitHub, clone your fork
git clone git@github.com:<you>/lobby-hub-rs.git && cd lobby-hub-rs
git remote add upstream https://github.com/Lobotomy-Labs/lobby-hub-rs.git
# 2. short-lived branch off main
git switch -c feat/my-change
# 3. commit with a DCO sign-off and a Conventional Commit subject
git commit -s -m "feat(scope): imperative summary"
# 4. push to your fork and open the PR
git push -u origin feat/my-change
gh pr create --repo Lobotomy-Labs/lobby-hub-rs --base main --fill
```

- **Branches:** `feat/<slug>`, `fix/<slug>`, `docs/<slug>`, `chore/<slug>`, `refactor/<slug>`,
  `test/<slug>`, `perf/<slug>`, `ci/<slug>`, `build/<slug>`. `main` is the only long-lived branch.
- **Commits:** Conventional Commits (`<type>(<scope>): <imperative summary>`) and a DCO sign-off
  (`git commit -s`, [developercertificate.org](https://developercertificate.org/)). No CLA form.
- **Gates:** the repo's `.github/workflows/ci.yml` is the source of truth; run it locally before
  pushing — `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  `cargo test --locked`, `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps`, plus `sh -n`
  on install scripts. A PR merges only with CI green.
- **Licence:** MIT OR Apache-2.0; contributions are accepted under the same dual licence.
- **Labels:** `good first issue` marks scoped starter work (file pointer + expected test);
  `build-request` feeds the community loop. See [docs/LABELS.md](docs/LABELS.md).
- **Community loop:** issues, feature requests and build requests go through
  `community-build scan` → `plan` (master brain) → `build` (branch, gates, PR) → `release`
  (next tagged version); see
  [community-build-rs](https://github.com/Lobotomy-Labs/community-build-rs) and the
  *Community loop* section of
  [HOW-IT-WORKS.md](https://github.com/Lobotomy-Labs/lobotomy-stack/blob/main/HOW-IT-WORKS.md).
- **After merge:** a release is tagged `vX.Y.Z` (matching `Cargo.toml`), the release workflow
  builds artifacts + `SHA256SUMS` and publishes the GitHub release automatically.
- **Conduct:** [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). **Security:** report privately, see
  [SECURITY.md](SECURITY.md).
