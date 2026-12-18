# Security policy

## Reporting a vulnerability

Please report it **privately**, not in a public issue: go to the **Security** tab of this
repository, choose **Report a vulnerability**, and fill in the form.

Include what happens, the steps to reproduce it (request, CLI flags, version / commit), and the
impact.

## What is in scope

- `lobby-hub` HTTP server: request parsing, the 16 KiB `/ask` body cap, query handling, route
  dispatch, validation limits, token gate (`--token`, `X-Lobby-Token`, `Authorization: Bearer`,
  `?token=`), CORS and CSP headers.
- The `lobby` bridge: binary resolution, `lobby group --help` probe, argv construction and
  subprocess timeout/kill.
- The page: escaping of model text and receipt previews, inline script embedding, absence of
  external loads.
- `install.sh`: atomic binary replacement, plugin copy paths, systemd unit content.
- The Hermes plugins: desktop `plugin.js` and dashboard `dist/index.js` (thin iframes).

## What is not a vulnerability by itself

- **The port is open by default.** `lobby-hub` binds `0.0.0.0:8790` without auth unless
  `--token` is passed. Anyone who can reach the port can ask the group (which invokes the
  installed `lobby`, consuming model calls) and read receipt previews. Run it on a trusted
  LAN/Tailscale network, bind `127.0.0.1`, or set `--token`. HTTP is plaintext; use a tunnel/VPN
  if you need confidentiality.
- **CORS is `Access-Control-Allow-Origin: *`.** This is deliberate: the Hermes Desktop
  `SandboxedFrame` runs the page in an opaque origin, so its `/ask` fetch is cross-origin. The
  hub uses no cookies and no ambient credentials, so `*` grants nothing a direct request could
  not already do; `--token` still applies.
- **`GET /health` is unauthenticated** even with `--token`. It exposes only service version,
  binary path, receipts directory and availability.
- **Model output is shown to the requester.** It is rendered with `textContent` in the page and
  HTML-escaped in server-rendered receipts; it is never interpreted as HTML or shell.
- **No `X-Frame-Options` header.** The page is designed to be embedded by the local Hermes
  desktop/dashboard iframes; CSP `frame-ancestors` restricts framing to
  `'self' http://127.0.0.1:* http://localhost:* file: app:`.
- **Receipt previews** are read from `~/.local/share/lobby/group-receipts` (files written by
  `lobby`) and truncated to 160 characters; the directory is trusted local state.

## Controls in the code

- **No shell.** `lobby` is executed with `std::process::Command::new(bin).args(&args)`; the
  question is a single argv entry and is never interpolated into a shell string.
- **Validation.** Question trimmed 1..=4000 chars; users 1..=64; max_profiles 1..=32; effort
  `auto|low|medium|high`; profile names `^[a-z0-9_-]+$` (max 64 chars); request body ≤ 16 KiB;
  requests over 1 MiB `Content-Length` rejected before reading; JSON nesting depth capped at 64.
- **Timeout.** `lobby group ask` is polled and killed after `--timeout` (default 180 s); outputs
  are drained concurrently on threads; error text is capped at 2000 characters in responses.
- **No secret logging.** Logs print method, path (without query string) and status only. The
  optional hub token is never logged; `lobby`'s own credentials/config are never read by the hub.
- **Headers.** `Cache-Control: no-store`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, CSP `default-src 'self'`, `base-uri 'none'`,
  `form-action 'self'`; inline styles and script only; no external assets.
- **Page embedding.** Token embedded in the inline script is JSON-quoted with `<` and `>` as
  `\u003c` / `\u003e`, so it cannot terminate the script tag.
- **Atomic install.** `install.sh` writes `lobby-hub.new`, `chmod 755`, then `mv -f`, avoiding
  partial or busy binaries on reinstall.

## Automated checks

CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`, clippy with `-D warnings`, the full
test suite (including token gating, validation, HTML escaping, timeout kill and argv-exact
integration tests), rustdoc with `-D warnings`, a release build, `sh -n install.sh` and
`node --check` on both plugins. `.github/workflows/audit.yml` runs `cargo audit` on lockfile
changes and weekly. The crate has **zero external dependencies**; `deny.toml` is included for
`cargo deny check`.
