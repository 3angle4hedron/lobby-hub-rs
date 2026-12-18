<div align="center">

<pre>
█░░ █▀█ █▀▄ █▀▄ █░█ ░ █░█ █░█ █▀▄
█▄▄ █▄█ █▄█ █▄█ ░█░ ░ █▀█ █▄█ █▄█
</pre>

**Ask a group of Hermes profiles from Hermes Desktop, the web dashboard and your phone.**

[![Rust](https://img.shields.io/badge/rust-2021-orange?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org)
[![CI](https://img.shields.io/github/actions/workflow/status/hunterlaidlawwork/lobby-hub-rs/ci.yml?branch=main&style=flat-square&label=CI)](https://github.com/hunterlaidlawwork/lobby-hub-rs/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](LICENSE)
[![platform](https://img.shields.io/badge/platform-Linux-9aa7b4?style=flat-square&logo=linux&logoColor=white)](#requirements)
[![Hermes](https://img.shields.io/badge/for-Hermes%20Agent-8a5cf6?style=flat-square)](https://hermes-agent.nousresearch.com/docs)
[![Android](https://img.shields.io/badge/phone-Rust%20%2F%20egui-3ddc84?style=flat-square&logo=android&logoColor=white)](https://github.com/hunterlaidlawwork/powerkit-android)
[![version](https://img.shields.io/badge/version-0.1.0-informational?style=flat-square)](https://github.com/hunterlaidlawwork/lobby-hub-rs/releases/latest)

<img src="docs/img/web.png" width="320" alt="Lobby Group mobile-first page served by lobby-hub">

</div>

---

## What this part is

**What:** Zero-dependency Rust HTTP server on port 8790 that turns the installed lobby group ask command into a mobile-first page, JSON API, Hermes Desktop sidebar page, web dashboard tab and Android screen.
**Why:** Puts one group-question surface in every place the user already is, with token gating and argv-only calls to the lobby binary.
**Interfaces:** CLI `lobby-hub --bind ADDR --port 8790 [--token TOKEN] [--timeout SECS] [--lobby-bin PATH]`; HTTP `GET http://127.0.0.1:8790/health`, `POST http://127.0.0.1:8790/ask`, `GET http://127.0.0.1:8790/api/group?question=...&users=N`, `GET http://127.0.0.1:8790/api/receipts`; plugins Hermes Desktop sidebar page Lobby, web dashboard tab Lobby (after Kanban)
**Health:** `curl -fsS http://127.0.0.1:8790/health`
**Depends on:** lobby-multiplayer-rs · **Used by:** powerkit-android, hermes-tui-rs, audit-agent-rs · self-description: `stack-part.json`

## About

`lobby-hub` is a zero-dependency Rust HTTP server on port **8790** that turns the installed
[`lobby group ask`](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs) logic into a
mobile-first page, a JSON API, a Hermes Desktop sidebar page, a web dashboard tab and a native
Android screen. It validates every field, runs the installed `lobby` binary with argv only
(never a shell), and shows the plan, each answer, peer asks, the chair verdict and the receipt
path.

The page is plain HTML with inline CSS and a small inline script — no external assets, no
framework. The same page lives in Hermes Desktop (sidebar **Lobby**), the web dashboard tab
**Lobby** (after Kanban), and the Android app's **Lobby Group** screen.

### What you get

- **One `POST /ask`** — question, active users, chosen profiles, effort and max profiles; runs `lobby group ask --json` with an argv list, never a shell.
- **Plan → answers → verdict → receipt** — the page shows the selected profiles and scores, each seat's answer, peer asks, the chair verdict and the receipt path; the last 5 receipts stay in the tab.
- **Phone first** — one self-contained HTML document with inline CSS and a tiny inline script; no external assets, no framework.
- **Everywhere you ask** — the same page embeds in Hermes Desktop (sidebar **Lobby**), the web dashboard tab **Lobby** (after Kanban) and the native Rust/egui Android screen.
- **Token gate and strict validation** — every route except `/health` can require `--token`; body ≤ 16 KiB, question ≤ 4000 chars, users 1–64, profile names `^[a-z0-9_-]+$`.
- **Fails loudly** — `400` validation, `401` token, `413` body, `503` when `lobby group` is missing, `502` lobby failure, `504` timeout (default 180 s).

## Quick start

```sh
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs.git
cd lobby-hub-rs
./install.sh                  # build, install ~/.local/bin/lobby-hub, systemd --user unit, Hermes plugins

lobby-hub --bind 0.0.0.0 --port 8790
# or gate every route except /health with a token
lobby-hub --bind 0.0.0.0 --port 8790 --token <TOKEN>
curl -sS http://127.0.0.1:8790/health
```

## Get the whole stack

Four core Rust repos work together; each covers a different job. Optional add-ons plug into the
same profiles, keys and receipts.

| Repo | Why it matters |
|---|---|
| **[hermes-powerkit](https://github.com/hunterlaidlawwork/hermes-powerkit)** | Setup and orchestration: `setup` writes the merged SOUL and working rules, consolidates skills, builds focused profiles (`new-profile`, `build-agents`), flips the token ON/OFF switch, runs the hub on **:8788** and the egui app. |
| **[littlebit-hermes-rs](https://github.com/hunterlaidlawwork/littlebit-hermes-rs)** | Per-profile tiny local models: builds and verifies a pack from each Powerkit profile, compounds packs, distills a dataset and serves tiny models multi-seat (`littlebit multi`). |
| **[lobby-multiplayer-rs](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs)** | Multi-agent build board: atomic claims, fenced worktrees, one gate to `main`, and `lobby group ask` with auto effort, peer asks and a chaired synthesis. |
| **[free-council-rs](https://github.com/hunterlaidlawwork/free-council-rs)** | Tracks free LLM providers and models daily, serves a phone page that pastes keys into `~/.hermes/.env`, pins seats as Hermes profiles and runs parallel councils across free seats. |

Add-ons:

| Repo | Why it matters |
|---|---|
| **[lobby-hub-rs](https://github.com/hunterlaidlawwork/lobby-hub-rs)** | In-app group hub on **:8790**: Lobby Group page plus Hermes Desktop and dashboard plugins that call `lobby group ask`. |
| [hermes-tui-rs](https://github.com/hunterlaidlawwork/hermes-tui-rs) | Terminal front-end for the Hermes stack — clean-room Rust ratatui TUI: streaming Hermes chat, tool cards, @file mentions, stack panel. |
| [researcher-loop-rs](https://github.com/hunterlaidlawwork/researcher-loop-rs) | Free research cron (BluePages skills, arXiv, OpenAlex, Crossref, PubMed, HF, GitHub, Wikipedia) feeding LittleBit datasets. |

One command installs the three core tools that ship together (powerkit, lobby, littlebit):

```sh
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit
./install-stack.sh          # builds powerkit, then setup builds lobby + littlebit and wires skills
hermes-powerkit setup       # SOUL, rules, skills, config, plugins, LSP — asks where files go
```

Or install each repo by hand, then wire them with `hermes-powerkit setup`:

```sh
# 1. hermes-powerkit — setup, orchestration, hub :8788, egui app, token switch
git clone https://github.com/hunterlaidlawwork/hermes-powerkit ~/projects/hermes-powerkit
cd ~/projects/hermes-powerkit && cargo build --release
install -m755 target/release/hermes-powerkit ~/.local/bin/hermes-powerkit

# 2. littlebit-hermes-rs — packs, distillation, multi-seat tiny models
git clone https://github.com/hunterlaidlawwork/littlebit-hermes-rs ~/projects/littlebit-hermes-rs
cd ~/projects/littlebit-hermes-rs && ./install.sh

# 3. lobby-multiplayer-rs — multi-agent board + lobby group ask
git clone https://github.com/hunterlaidlawwork/lobby-multiplayer-rs ~/projects/lobby-multiplayer-rs
cd ~/projects/lobby-multiplayer-rs && ./install.sh

# 4. free-council-rs — free LLM tracker, phone key page, councils
git clone https://github.com/hunterlaidlawwork/free-council-rs ~/projects/free-council-rs
cd ~/projects/free-council-rs && ./install.sh

# 5. lobby-hub-rs (add-on) — in-app group hub on :8790
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs ~/projects/lobby-hub-rs
cd ~/projects/lobby-hub-rs && ./install.sh

hermes-powerkit setup       # wire Hermes: SOUL, rules, skills, profiles, config
```

Checks: `littlebit --root ~/.local/share/littlebit packs verify` and
`curl -sS http://127.0.0.1:8790/health`.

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
group answer: plan, two answers, chair verdict and receipt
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

Paths are printed with the home directory shortened to `~`.

```sh
$ curl -sS http://127.0.0.1:8790/health
{"ok":true,"service":"lobby-hub","version":"0.1.0","lobby_group_available":true,
 "lobby_binary":"~/.local/bin/lobby",
 "receipts_dir":"~/.local/share/lobby/group-receipts",
 "host":"0.0.0.0","port":8790}
```

Real `POST /ask` (one profile + chair, effort low): **HTTP 200**, 1,408 bytes, **27.935 s** wall.
`summary` came back as:

```
Plan — profiles: repo-engineer · score: repo-engineer=0 · effort: low
Answer — repo-engineer [low]
  2 + 2 = 4.
Chair verdict (default) — As repo-engineer noted, 2 + 2 = 4.
Receipt — ~/.local/share/lobby/group-receipts/20261218T082246Z-e65dfc17.json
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

## Requirements

- **Linux** for `install.sh` (writes and restarts a systemd `--user` unit on port 8790); build and
  run the `lobby-hub` binary with Rust stable elsewhere.
- **Rust stable** with `clippy` and `rustfmt` for source builds; `sh` for `install.sh`; Node 22 only
  for checking the two plugin scripts.
- **`lobby`** on `PATH`, `~/.local/bin`, `~/.cargo/bin`, `~/.hermes/tools` or `$LOBBY_BIN` /
  `--lobby-bin`, built with the `group` subcommand from `lobby-multiplayer-rs`. Without it, `/ask`
  returns `503` and `/health` reports `lobby_group_available: false`.
- **Hermes** with the desktop and/or web dashboard for the embedded pages (the hub itself needs no
  Hermes install).
- A reachable port (default **8790**); plain HTTP, so bind `127.0.0.1`, use a tunnel/Tailscale, or
  set `--token` on shared networks.

## Tests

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
[user manual](docs/MANUAL.md).

## License

MIT — see [LICENSE](LICENSE).

README presentation inspired by [@noname-tools/noname](https://github.com/noname-tools/noname). Not affiliated.
