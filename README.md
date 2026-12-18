# lobby-hub-rs

**Ask a group of Hermes profiles from Hermes Desktop, the web dashboard and your phone.**

<br>

[![ci](https://img.shields.io/github/actions/workflow/status/hunterlaidlawwork/lobby-hub-rs/ci.yml?branch=main&label=ci)](https://github.com/hunterlaidlawwork/lobby-hub-rs/actions/workflows/ci.yml) [![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE) [![version 0.1.0](https://img.shields.io/badge/version-0.1.0-informational.svg)](https://github.com/hunterlaidlawwork/lobby-hub-rs/releases/latest)

`lobby-hub` is a zero-dependency Rust HTTP server on port **8790** that turns the installed
[`lobby group ask`](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs) logic into a
mobile-first page, a JSON API, a Hermes Desktop sidebar page, a web dashboard tab and a native
Android screen. It validates every field, runs the installed `lobby` binary with argv only
(never a shell), and shows the plan, each answer, peer asks, the chair verdict and the receipt
path.

![Lobby Group mobile-first page served by lobby-hub](docs/img/web.png)

The page is plain HTML with inline CSS and a small inline script — no external assets, no
framework. The same page lives in Hermes Desktop (sidebar **Lobby**), the web dashboard tab
**Lobby** (after Kanban), and the Android app's **Lobby Group** screen.

## Phone companion

The native Rust/egui Android app in
[`powerkit-android`](https://github.com/hunterlaidlawwork/powerkit-android) now has two screens:
**Buttons** (powerkit-hub on :8788) and **Lobby Group** (lobby-hub on :8790). Question field,
users stepper, effort selector, **Ask group** button; the answer summary and receipt path come
straight from `/ask`.

<p>
  <img src="docs/img/phone-lobby.png" alt="Android Lobby Group screen before asking" width="260">
  &nbsp;&nbsp;
  <img src="docs/img/phone-result.png" alt="Android Lobby Group screen with a real group result" width="260">
</p>

Both phone pictures are real screenshots from a Galaxy S25 (SM-S938W, `R5CY425BGGX`) running the
APK built by `android/build-apk.sh` and installed with `adb install -r`. The second shows a real
group answer: plan (`eni`, `sable-true-jailbreak`), two answers, chair verdict and receipt
`~/.local/share/lobby/group-receipts/20261218T082612Z-bc37ec75.json`.

## Routes

| Route | What it does |
| --- | --- |
| `GET /` | Mobile-first **Lobby Group** page: question textarea, users (1–64, default 1), profile checkboxes + **All profiles**, effort `auto|low|medium|high`, optional max profiles, **Ask the group** button; result panel and last 5 receipts. |
| `POST /ask` | JSON `{question, users, profiles|"all"|"auto", effort, max_profiles}` → runs `lobby group ask --question … --users … [--profiles …] [--max-profiles …] --effort … --json`. Returns `{ok, result, summary, receipt}`. |
| `GET /api/group?question=…&users=N` | Query-string twin of `/ask` (`profiles`, `effort`, `max_profiles` optional). Handy for hub buttons and phones. |
| `GET /api/receipts` | Last 5 files from `~/.local/share/lobby/group-receipts` (name, mtime, preview). |
| `GET /health` | `{ok, service, version, lobby_group_available, lobby_binary, receipts_dir, host, port}`. |

Status codes: `400` validation, `401` token required/wrong, `413` body > 16 KiB, `503` lobby or
`lobby group` missing (with `"error":"lobby group not installed yet — build lobby-multiplayer-rs"`),
`502` lobby failed, `504` timeout (default 180 s, `--timeout`).

## Measured on the development machine (18 Dec 2026)

```sh
$ curl -sS http://127.0.0.1:8790/health
{"ok":true,"service":"lobby-hub","version":"0.1.0","lobby_group_available":true,
 "lobby_binary":"/home/hunter/.local/bin/lobby",
 "receipts_dir":"/home/hunter/.local/share/lobby/group-receipts",
 "host":"0.0.0.0","port":8790}
```

Real `POST /ask` (one profile + chair, effort low): **HTTP 200**, 1,408 bytes, **27.935 s** wall.
`summary` came back as:

```
Plan — profiles: repo-engineer · score: repo-engineer=0 · effort: low
Answer — repo-engineer [low]
  2 + 2 = 4.
Chair verdict (default) — As repo-engineer noted, 2 + 2 = 4.
Receipt — /home/hunter/.local/share/lobby/group-receipts/20261218T082246Z-e65dfc17.json
```

Run with the `lobby` binary absent or lacking `group`, the same POST returns **HTTP 503**:

```json
{"ok":false,"code":"lobby_missing","error":"lobby group not installed yet — build lobby-multiplayer-rs"}
```

`cargo test --workspace` passes **31 tests**: 24 unit tests plus 7 integration scenarios that
spawn the real `lobby-hub` process, talk over TCP and use fake `lobby` shell scripts to assert
the exact argv, the timeout, failures, token gating, validation, receipts escaping and CORS.

## Install

```sh
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs.git
cd lobby-hub-rs
./install.sh
```

`install.sh` builds the release binary (Rust stable), installs `~/.local/bin/lobby-hub`, writes
`~/.config/systemd/user/lobby-hub.service` with
`ExecStart=%h/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790`, restarts the service, copies the
Hermes Desktop plugin to `~/.hermes/desktop-plugins/lobby/plugin.js` and the dashboard plugin to
`~/.hermes/plugins/lobby/dashboard/`, then prints the LAN and Tailscale URLs. It replaces the
binary atomically (`cp` + `mv`) so re-running it while the service is up does not hit `ETXTBSY`.

The hub calls the installed `lobby` binary from `PATH`, `~/.local/bin`, `~/.cargo/bin`,
`~/.hermes/tools` or `$LOBBY_BIN` / `--lobby-bin`. Build `lobby-multiplayer-rs` with the
`group` subcommand and put `lobby` on `PATH`; `/health` reports `lobby_group_available`.

```sh
lobby-hub [--bind ADDR] [--port PORT] [--timeout SECS] [--token TOKEN]
          [--lobby-bin PATH] [--receipts-dir DIR] [--profiles-dir DIR]
```

## Hermes plugins (thin iframes)

- **Desktop** — `~/.hermes/desktop-plugins/lobby/plugin.js` (source: `hermes/desktop/plugin.js`):
  sidebar row **Lobby** (`codicon: organization`), full page `/lobby` with
  `SandboxedFrame http://127.0.0.1:8790/`, status-bar chip **Lobby**, and ⌘K command
  **Lobby: Open group**. Reload with ⌘K → **Reload desktop plugins**.
- **Web dashboard** — `~/.hermes/plugins/lobby/dashboard/{manifest.json,dist/index.js}` (source:
  `hermes/dashboard/`): name `lobby`, label **Lobby**, icon **Users**, tab `/lobby` after
  `kanban`, thin iframe to `http://<current hostname or 127.0.0.1>:8790/`.

No group logic lives in JavaScript: the plugins only embed the hub page.

## Security model

- User input never reaches a shell: `lobby` runs through `std::process::Command` with an argv
  list. Question ≤ 4000 chars, users 1–64, max_profiles 1–32, profile names `^[a-z0-9_-]+$`,
  effort `auto|low|medium|high`, body ≤ 16 KiB.
- Model output is rendered with `textContent` in the page (and HTML-escaped server-side for
  receipts), so model text cannot inject HTML or script.
- CSP: `default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src
  'self' http://127.0.0.1:* http://localhost:*; frame-ancestors 'self' http://127.0.0.1:*
  http://localhost:* file: app:`; `Cache-Control: no-store` everywhere; no `X-Frame-Options` so
  the desktop/dashboard iframes work. No external loads.
- `--token TOKEN` gates every route except `/health` (header `X-Lobby-Token`, `Authorization:
  Bearer`, or `?token=`). Without `--token` the hub trusts the LAN/Tailscale network — bind
  `127.0.0.1` or set `--token` on shared networks. Traffic is plain HTTP.
- No API keys are read, logged or stored by the hub. Request logs contain method, path and
  status only — never the question, body or token.
- CORS is `Access-Control-Allow-Origin: *` so the sandboxed desktop iframe (opaque origin) can
  call `/ask`; the hub has no cookies or ambient credentials.

See [SECURITY.md](SECURITY.md) and [docs/MANUAL.md](docs/MANUAL.md).

## Part of the stack

- **[lobby-multiplayer-rs](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs)** — the
  `lobby` binary; `lobby group ask` auto-selects profiles by relevance, scales effort from
  `--users`, routes ASK lines between profiles, chairs a synthesis and writes receipts.
- **lobby-hub-rs** (this repo) — the surface that makes `lobby group ask` usable in Hermes
  Desktop, the dashboard and on the phone.
- **[hermes-powerkit](https://github.com/hunterlaidlawwork/hermes-powerkit)** — the profiles
  and skills that `lobby group` selects from `~/.hermes/profiles`.
- **[powerkit-android](https://github.com/hunterlaidlawwork/powerkit-android)** — the native
  Rust/egui Android companion with the **Buttons** and **Lobby Group** screens.

## Development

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

See [CONTRIBUTING.md](CONTRIBUTING.md), [ARCHITECTURE.md](ARCHITECTURE.md) and the
[user manual](docs/MANUAL.md). License: [MIT](LICENSE).
