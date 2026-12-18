# Changelog

## Unreleased

- `/ask` and `/api/group` accept `profiles: "auto"` (omits `--profiles`, so `lobby group ask`
  auto-selects by relevance); the Android **Lobby Group** screen sends `auto`.
- `lobby group` JSON reading matches the real output shape: `effort_plan.selected`,
  `selected` answers, `peer_asks[].excerpt`, `chair.answer` + `chair.profile`, `receipt`, `errors`.

## 0.1.0 (18 Dec 2026)

First release: the Lobby Group surface for `lobby group ask` in Hermes Desktop, the web
dashboard and on the phone.

- **Rust server `lobby-hub`** (zero dependencies, std only): listens on `0.0.0.0:8790` by default
  (`--bind`, `--port`, `--timeout`, `--token`, `--lobby-bin`, `--receipts-dir`, `--profiles-dir`).
  Routes: `GET /` (mobile-first page), `POST /ask`, `GET /api/group`, `GET /api/receipts`,
  `GET /health`.
- **Page**: title **Lobby Group**; question textarea (4000 chars), users number input (1–64,
  default 1), profiles checkboxes from `~/.hermes/profiles` with **All profiles** toggle, effort
  select (`auto`/`low`/`medium`/`high`), optional max profiles, **Ask the group** button; inline
  JS `fetch` POSTs JSON to `/ask` and renders plan, answers with effort badges, peer asks
  (from → to, question, excerpt), chair verdict, errors, receipt path; last 5 receipts list.
  Inline CSS/JS only, no external assets, CSP + `no-store`, iframe-friendly (`frame-ancestors`,
  no `X-Frame-Options`), text inserted with `textContent`.
- **Validation and safety**: question length, users 1..64, max_profiles 1..32, effort whitelist,
  profile names `^[a-z0-9_-]+$`, body cap 16 KiB, JSON depth cap, 2 KiB error cap. `lobby` runs
  via `Command::args` only — never a shell. Missing `lobby`/`group` returns
  `503 {"error":"lobby group not installed yet — build lobby-multiplayer-rs"}`; timeout kills
  the child and returns `504`.
- **Optional token**: `--token` gates every route except `/health` via `X-Lobby-Token`,
  `Authorization: Bearer`, or `?token=`; the page embeds it when opened with `?token=`.
- **Hermes Desktop plugin** `~/.hermes/desktop-plugins/lobby/plugin.js` (shipped at
  `hermes/desktop/plugin.js`): sidebar row **Lobby**, page `/lobby` iframing
  `http://127.0.0.1:8790/`, status-bar chip **Lobby**, ⌘K **Lobby: Open group**.
- **Web dashboard plugin** `~/.hermes/plugins/lobby/dashboard/{manifest.json,dist/index.js}`
  (shipped at `hermes/dashboard/`): name `lobby`, label **Lobby**, icon **Users**, tab `/lobby`
  after `kanban`, thin iframe to `http://<hostname or 127.0.0.1>:8790/`.
- **`install.sh`**: release build, atomic install to `~/.local/bin/lobby-hub`, systemd user unit
  (`ExecStart=%h/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790`), enable + restart, both plugin
  copies, health check, LAN/Tailscale URL print and restart hint.
- **Phone companion**: `powerkit-android` Android app (Rust/egui) gains a **Lobby Group** screen:
  shared host, lobby port 8790, question field, users stepper, effort selector, **Ask group**
  (`POST /ask` with `profiles: "auto"`), result summary + receipt. Rebuilt with
  `android/build-apk.sh`, installed on `R5CY425BGGX` and verified with a real group answer.
- **Tests**: 31 (24 unit + 7 integration against the real binary over TCP with fake `lobby`
  shell scripts covering argv exactness/shell-injection, validation, token gate, receipts
  escaping, timeout, failure, non-JSON output, CORS/404).
- **Repo**: README with real screenshots (`docs/img/web.png`, `phone-lobby.png`,
  `phone-result.png`), ARCHITECTURE, docs/MANUAL, SECURITY, CONTRIBUTING, RELEASE_NOTES,
  LICENSE MIT, CI/audit/release workflows, Dependabot, issue/PR templates, rustfmt/clippy/deny.
