# Lobby Group hub — user manual

`lobby-hub` serves the **Lobby Group** page and API on port **8790**, and on every request runs
the installed `lobby group ask --json` from
[lobby-multiplayer-rs](https://github.com/hunterlaidlawwork/lobby-multiplayer-rs).

## 1. Requirements

- Rust stable (`cargo`, `clippy`, `rustfmt`) to build.
- The `lobby` binary with the `group` subcommand (`lobby group --help` must exit 0), usually
  `~/.local/bin/lobby`. Build it from `lobby-multiplayer-rs`.
- Hermes profiles under `~/.hermes/profiles` (listed as checkboxes on the page). Without them
  the page still works with **All profiles** / auto-select.
- Optional: systemd user session for the service; Android SDK + adb for the phone app.

Check availability at any time:

```sh
curl -sS http://127.0.0.1:8790/health
```

`lobby_group_available` is `true` only when a `lobby` binary is found and `lobby group --help`
exits 0.

## 2. Install and run

```sh
git clone https://github.com/hunterlaidlawwork/lobby-hub-rs.git
cd lobby-hub-rs
./install.sh
```

The installer:

1. builds `target/release/lobby-hub`;
2. atomically replaces `~/.local/bin/lobby-hub` (so re-install works while the service runs);
3. copies `hermes/desktop/plugin.js` → `~/.hermes/desktop-plugins/lobby/plugin.js`;
4. copies `hermes/dashboard/manifest.json` and `dist/index.js` → `~/.hermes/plugins/lobby/dashboard/`;
5. writes `~/.config/systemd/user/lobby-hub.service` with
   `ExecStart=%h/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790`;
6. reloads systemd, enables and restarts the unit, waits for `/health` and prints the local,
   LAN and Tailscale URLs plus restart hints.

Environment overrides: `PREFIX` (default `~/.local`), `HERMES_PLUGIN_HOME` (default `~/.hermes`;
not a profile directory), `XDG_CONFIG_HOME` (default `~/.config`), `PORT` (default 8790).

Run it by hand instead:

```sh
~/.local/bin/lobby-hub --bind 0.0.0.0 --port 8790 --timeout 180
```

Service commands:

```sh
systemctl --user status lobby-hub.service
systemctl --user restart lobby-hub.service   # after a binary/unit change
journalctl --user -u lobby-hub.service -f
```

## 3. The page

Open `http://127.0.0.1:8790/` (or `http://<LAN-IP>:8790/`, `http://<tailscale-ip>:8790/`).

- **Question**: up to 4000 characters.
- **People / agents active**: 1–64, default 1; passed as `--users`, which scales how many
  profiles and how much effort `lobby group` uses.
- **Effort**: `auto`, `low`, `medium`, `high`.
- **Max profiles** (optional): 1–32 → `--max-profiles`.
- **Profiles**: **All profiles** is ticked by default (sends `"all"`). Untick it to pick
  specific profiles from `~/.hermes/profiles` (sends a name list). At least one is required.
  The API also accepts `"auto"` to let lobby auto-select by relevance (this is what the Android
  app sends).
- **Ask the group** posts JSON to `/ask`. While it runs the button is disabled; the group can
  take minutes depending on profiles and effort. The timeout is 180 s by default (`--timeout`).

The result panel renders:

- **Plan**: selected profiles, per-profile scores, effort (`global_effort`, plus asked effort),
  seats (`k`);
- **Answers**: each profile with an effort badge, the full answer (or its error), and any
  nested peer findings;
- **Peer asks**: `from → to`, question, answer excerpt (or error);
- **Chair verdict**: the default-profile synthesis, labelled with its profile;
- **Errors** and the **Receipt** path.

Below the form, **Recent receipts** lists the last 5 files in
`~/.local/share/lobby/group-receipts` (newest first, filename, UTC time, 160-char preview).

Page CSS/JS is inline; the page loads no external fonts, scripts or images. Model text is
inserted with `textContent`.

## 4. API

### `POST /ask`

```sh
curl -sS -X POST http://127.0.0.1:8790/ask \
  -H 'Content-Type: application/json' \
  -d '{"question":"Should we ship the release?","users":2,"profiles":["repo-engineer"],"effort":"low"}'
```

Valid fields: `question` (required, ≤ 4000 chars), `users` (1–64, default 1), `profiles`
(`"all"`, `"auto"`, array of names, or CSV; default `"all"`), `effort`
(`auto|low|medium|high`, default `auto`), `max_profiles` (1–32, optional). Profile names must
match `^[a-z0-9_-]+$`.

Success (`200`):

```json
{"ok":true,"result":{"effort_plan":{…},"selected":[…],"peer_asks":[…],"chair":{…},"receipt":"…"},
 "summary":"Plan — …\nAnswer — …","receipt":"/home/…/group-receipts/20261218T082246Z-e65dfc17.json"}
```

Errors:

| HTTP | `code` | Meaning |
| --- | --- | --- |
| 400 | `validation` | Missing/oversized/question fields, bad effort/profiles/users/max_profiles, bad JSON. |
| 401 | `unauthorized` | `--token` set and token missing/wrong. |
| 413 | `too_large` | Body over 16 KiB. |
| 503 | `lobby_missing` / `lobby_group_missing` | No `lobby` binary or it lacks `group`. Error text: `lobby group not installed yet — build lobby-multiplayer-rs`. |
| 502 | `lobby_failed` / `empty_output` | `lobby group ask` exited non-zero or printed nothing. |
| 504 | `timeout` | `lobby group ask` exceeded `--timeout` and was killed. |

Example error payload:

```json
{"ok":false,"code":"validation","error":"users must be between 1 and 64 (got 99)"}
```

### `GET /api/group`

Same result as `POST /ask`; values in the query string:

```sh
curl -sS 'http://127.0.0.1:8790/api/group?question=Say+hi&users=1&profiles=auto&effort=low'
```

### `GET /api/receipts`

```json
{"ok":true,"receipts_dir":"/home/hunter/.local/share/lobby/group-receipts",
 "receipts":[{"name":"20261218T082246Z-e65dfc17.json","modified":1766046166,
              "modified_utc":"2026-12-18 08:22 UTC","preview":"{ \"question\": …"}]}
```

### `GET /health`

Always open (no token). Returns service name, version, `lobby_group_available`,
`lobby_binary`, `receipts_dir`, bind host and port.

## 5. Optional token

Start with `--token <secret>` (or add it to the systemd unit). Every route except `/health`
then requires one of:

- header `X-Lobby-Token: <secret>`
- header `Authorization: Bearer <secret>`
- query `?token=<secret>`

When the page is opened with `?token=<secret>`, the server embeds the token into the page script
so its fetches and receipt refresh carry the header automatically. Without `--token`, anyone who
can reach the port can ask the group and read receipts — trust your LAN/Tailscale network or set
a token.

## 6. Hermes Desktop plugin

The installer places `plugin.js` in `~/.hermes/desktop-plugins/lobby/`. In Hermes Desktop:

1. ⌘K → **Reload desktop plugins** (or restart the app).
2. Open sidebar **Lobby** (under the SESSIONS tab nav list), or ⌘K → **Lobby: Open group**, or
   click the **Lobby** status-bar chip.
3. The page is an iframe to `http://127.0.0.1:8790/` with an **Open in browser** button.

The plugin ships no logic beyond navigation/iframe. If the page shows a connection error, check
`systemctl --user status lobby-hub.service`.

## 7. Web dashboard plugin

Files: `~/.hermes/plugins/lobby/dashboard/manifest.json` and `dist/index.js`. Manifest: name
`lobby`, label **Lobby**, icon **Users**, tab `/lobby` after `kanban`, entry `dist/index.js`.
Reload the dashboard and open the **Lobby** tab (after Kanban). The iframe points at
`http://<current hostname or 127.0.0.1>:8790/`.

## 8. Phone app

The Android app in `powerkit-android` (`android/src/lib.rs`) has two tabs at the top:

- **Buttons** — the existing powerkit-hub screen (:8788), unchanged;
- **Lobby Group** — default screen: host (shared), lobby port (default 8790), question field,
  users stepper (− / +, 1–64), effort selector (auto/low/medium/high), **Profiles: auto**,
  big **Ask group** button, status line and result summary + receipt.

It sends `POST /ask` with `profiles: "auto"` and shows the hub's plain-text `summary` (or the
error text). Rebuild and install:

```sh
cd ~/Projects/powerkit-android/android
./build-apk.sh
adb -s R5CY425BGGX install -r build/powerkit-android.apk
adb -s R5CY425BGGX shell monkey -p dev.hunter.powerkit -c android.intent.category.LAUNCHER 1
```

The host must reach the hub's LAN or Tailscale IP (`100.76.227.103` on the development machine).
Tested on a Galaxy S25 (SM-S938W): real question → plan, two answers, chair verdict and receipt.

## 9. Troubleshooting

| Symptom | Check |
| --- | --- |
| `lobby_group_available:false` | `lobby group --help` exits 0? Is `lobby` on `PATH`, `~/.local/bin`, or set via `--lobby-bin` / `$LOBBY_BIN`? |
| POST returns `503 lobby_missing` | Install the `lobby` binary with the `group` subcommand. |
| POST returns `504 timeout` | Profiles took longer than `--timeout` (default 180 s). Raise `--timeout` or lower users/effort/max_profiles. |
| POST returns `502 lobby_failed` | Read the error message; run `lobby group ask --question … --dry-run` on the host to see the plan. |
| Phone cannot connect | Host/port fields on the phone must point at the machine's reachable IP; check `curl http://<ip>:8790/health` from the phone's network. |
| Desktop plugin not listed | Settings → Plugins or ⌘K **Reload desktop plugins**; verify `~/.hermes/desktop-plugins/lobby/plugin.js` exists. |
| Receipts empty | `~/.local/share/lobby/group-receipts` is created by `lobby group ask`; only successful group runs write receipts. |
