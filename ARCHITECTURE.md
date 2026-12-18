# Architecture

`lobby-hub-rs` is one small std-only Rust binary, one static HTML page, two thin Hermes plugins
and an installer. It owns no model logic: the installed `lobby` binary does the group work.

## Components

```
Hermes Desktop (iframe) ─┐
Web dashboard (iframe) ──┼──► lobby-hub :8790 ──argv──► lobby group ask … --json
Phone app (POST /ask) ───┘        │                          │
Browser / curl ──────────┘        │                          └──► ~/.local/share/lobby/group-receipts/
                                   └── /, /ask, /api/group, /api/receipts, /health
```

| Path | Role |
| --- | --- |
| `src/main.rs` | CLI flags (`--bind`, `--port`, `--timeout`, `--token`, `--lobby-bin`, `--receipts-dir`, `--profiles-dir`), bind and accept loop; one thread per connection. |
| `src/server.rs` | Raw HTTP/1.1 parser, routing, headers (CSP, no-store, CORS), token gate, HTML page rendering, JSON responses. |
| `src/validate.rs` | `AskRequest` parsing from JSON and query strings; limits and profile-name validation. |
| `src/lobby.rs` | Resolves the `lobby` binary (`--lobby-bin`, `$LOBBY_BIN`, `~/.local/bin`, `~/.cargo/bin`, `~/.hermes/tools`, `PATH`), probes `lobby group --help`, builds the argv list, runs it with a hard timeout draining stdout/stderr on threads. |
| `src/extract.rs` | Reads the `lobby group ask --json` result (`effort_plan`, `selected`, `peer_asks`, `chair`, `receipt`, `errors`) into a plain-text `summary`, keeping aliases for older shapes. |
| `src/receipts.rs` | Lists the newest 5 files in `~/.local/share/lobby/group-receipts` with UTC mtime and a one-line escaped preview. |
| `src/page.html` | The mobile-first **Lobby Group** page: inline CSS, inline JS, no external assets; renders model text with `textContent`. |
| `src/json.rs` | Minimal JSON parser and string escaper (no serde dependency). |
| `hermes/desktop/plugin.js` | Hermes Desktop plugin: page `/lobby`, sidebar nav row, status chip, ⌘K command; embeds `http://127.0.0.1:8790/`. |
| `hermes/dashboard/{manifest.json,dist/index.js}` | Web dashboard plugin tab `/lobby` (after `kanban`); iframe to `http://<hostname or 127.0.0.1>:8790/`. |
| `install.sh` | Builds release, atomically installs `~/.local/bin/lobby-hub`, writes and restarts `lobby-hub.service`, copies both plugins, prints URLs. |
| `tests/hub_it.rs` | 7 integration tests against the real binary and TCP using fake `lobby` shell scripts. |

## Request flow: `POST /ask`

1. Read request: body capped at 16 KiB (`413` beyond), headers lowercased, query split off path.
2. `OPTIONS` → `204` with CORS headers. `GET /health` is always open; every other route checks
   the optional token.
3. `parse_ask_json` validates: question trimmed 1..=4000 chars; users integer 1..=64 (default 1);
   `profiles` = `"all"`, `"auto"` (omit `--profiles`, let lobby auto-select), or an array/CSV of
   names matching `^[a-z0-9_-]+$` (max 64 chars, deduped); effort one of `auto|low|medium|high`;
   optional `max_profiles` 1..=32. Bad input → `400 {"ok":false,"code":"validation","error":…}`.
4. Resolve `lobby`; missing binary or `lobby group --help` failing → `503` with
   `lobby group not installed yet — build lobby-multiplayer-rs`.
5. `build_args` produces:
   `group ask --question Q --users N [--profiles all|csv] [--max-profiles M] --effort E --json`.
   `Command::new(bin).args(&args)` — argv only, no shell.
6. Run with timeout (default 180 s). stdout/stderr are drained concurrently so a large JSON
   answer cannot block the pipe while polling `try_wait`; timeout kills the child → `504`.
7. Parse stdout as JSON; respond `200 {"ok":true,"result":<lobby json>,"summary":"…","receipt":"…"}`.
   Non-JSON stdout is returned as `result`/`summary` strings. Non-zero exit → `502 lobby_failed`
   with capped stderr/stdout.

`GET /api/group` validates the same fields from the query string and reuses the same pipeline.

## Result rendering

The lobby JSON contract used for rendering:

- `effort_plan`: `selected:[{profile,score,effort}]`, `global_effort`, `requested_effort`, `k`, `users`
- `selected`: per-profile results with `profile`, `effort`, `score`, `answer`, `answer_excerpt`,
  `error`, `peer_findings`
- `peer_asks`: `{from, to, question, excerpt, ok, hop, ms, error}`
- `chair`: `{profile, ok, answer, error}`
- `receipt`: path string or null; `errors`: array of strings

The page renders plan (profiles, scores, effort, seats), answer cards (profile, effort badge,
full answer or error, nested peer findings), peer asks (from → to, question, excerpt/error),
chair verdict (with chair profile), errors and the receipt path. `summary` is the same content as
plain text — used by the Android app and as fallback when a shape is unrecognized.

## Security boundaries

- **Input**: ranges and regexes above; body cap; question never becomes a shell token.
- **Output**: model/receipt text is escaped server-side (`html_escape`) or inserted with
  `textContent`; the embedded token is JSON-quoted with `<`/`>` escaped as `\u003c`/`\u003e`.
- **Headers**: `CSP default-src 'self'` + inline styles/scripts + `frame-ancestors` allowing
  localhost/127.0.0.1/file/app for the Hermes iframes; `Cache-Control: no-store`;
  `X-Content-Type-Options: nosniff`; no `X-Frame-Options`; CORS `*` with no credentials.
- **Secrets**: the optional hub token is compared in memory; never printed or logged. `lobby`
  itself reads its own Hermes configuration; the hub never reads keys.
- **Trust model**: default bind `0.0.0.0:8790` trusts the LAN/Tailscale network. Use `--token`
  or bind `127.0.0.1` on shared networks. HTTP is plaintext.

## Build choices

- **Zero dependencies**: std `TcpListener`, a small JSON parser, no async runtime. The tree
  builds offline (`cargo build --offline`) and `cargo deny` has nothing external to clear.
- **Std-only HTTP**: one request per connection, `Connection: close`, 15 s read timeout,
  `Content-Length` body only.
- **Thin plugins**: iframes only, so the hub page is the single implementation of the UI.
- **Systemd user unit**: `%h/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790`, `Restart=on-failure`.
- **Phone**: the Android app talks directly to `/ask` (`POST` JSON) and displays the hub's
  `summary`; no WebView.
