# Release notes

## 0.1.0 — 18 Dec 2026

The first release of **lobby-hub-rs**: the Lobby Group surface for
[`lobby group ask`](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs) in Hermes
Desktop, the web dashboard and on the phone.

- **One zero-dependency Rust binary.** `lobby-hub` listens on `0.0.0.0:8790` and serves a
  mobile-first **Lobby Group** page (`GET /`), JSON `POST /ask`, query-string `GET /api/group`,
  recent receipts `GET /api/receipts` and `GET /health` with `lobby_group_available`.
- **Runs the installed `lobby`, safety first.** Input is validated (question ≤ 4000 chars, users
  1–64, max profiles 1–32, profile names `^[a-z0-9_-]+$`, effort auto/low/medium/high, 16 KiB
  body cap) and passed as argv to `lobby group ask … --json` with a timeout (default 180 s).
  No shell, no key logging. Missing `lobby group` returns a clear
  `503 lobby group not installed yet — build lobby-multiplayer-rs`.
- **Hermes Desktop plugin.** Sidebar row **Lobby**, full page iframe on `127.0.0.1:8790`,
  status-bar chip **Lobby**, ⌘K **Lobby: Open group**. Thin UI only.
- **Web dashboard plugin.** Tab **Lobby** (after Kanban, icon Users) iframing the hub on the
  current host.
- **`install.sh`** builds release, installs `~/.local/bin/lobby-hub`, writes and restarts
  `lobby-hub.service` (systemd --user), copies both plugins, checks `/health` and prints LAN and
  Tailscale URLs.
- **Phone.** The native Rust/egui Android app (`powerkit-android`) gains a **Lobby Group**
  screen: question, users stepper, effort, **Ask group** → `POST :8790/ask`, summary and
  receipt. Built and verified on a Galaxy S25 (`R5CY425BGGX`).
- **Verified.** Real `/ask` on the development machine: HTTP 200 in **27.935 s**, 1,408 bytes,
  receipt `~/.local/share/lobby/group-receipts/20261218T082246Z-e65dfc17.json`. Phone real
  answer screenshot in `docs/img/phone-result.png`. `cargo test --workspace`: 31 passing tests.

Install (Linux):

```sh
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs.git
cd lobby-hub-rs
./install.sh
```

Then reload desktop plugins (⌘K → **Reload desktop plugins**) and open **Lobby**. Full usage in
[docs/MANUAL.md](docs/MANUAL.md). History in [CHANGELOG.md](CHANGELOG.md).
