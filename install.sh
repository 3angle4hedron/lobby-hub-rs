#!/bin/sh
# Install lobby-hub: build the Rust server, install ~/.local/bin/lobby-hub, write and
# enable the systemd --user service `lobby-hub.service` on 0.0.0.0:8790, and install the
# Hermes desktop plugin + web dashboard plugin. Safe to run again.
#
# PREFIX overrides ~/.local; HERMES_PLUGIN_HOME overrides ~/.hermes for the plugin copies
# (defaults to ~/.hermes: the desktop app root, not a profile folder); XDG_CONFIG_HOME
# overrides ~/.config.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
hermes_home=${HERMES_PLUGIN_HOME:-$HOME/.hermes}
unit_dir=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
port=${PORT:-8790}

echo "== cargo build --release"
cargo build --release --locked --manifest-path "$here/Cargo.toml" --bin lobby-hub
bin="$here/target/release/lobby-hub"
if [ ! -x "$bin" ]; then
  target=$(cargo metadata --format-version 1 --no-deps --manifest-path "$here/Cargo.toml" \
    | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
  bin="$target/release/lobby-hub"
fi
[ -x "$bin" ] || { echo "lobby-hub binary not found after build" >&2; exit 1; }

echo "== install binary"
mkdir -p "$prefix/bin"
# Atomic replace: cp onto a running executable fails with ETXTBSY.
cp "$bin" "$prefix/bin/lobby-hub.new"
chmod 755 "$prefix/bin/lobby-hub.new"
mv -f "$prefix/bin/lobby-hub.new" "$prefix/bin/lobby-hub"

echo "== install Hermes desktop plugin"
mkdir -p "$hermes_home/desktop-plugins/lobby"
cp "$here/hermes/desktop/plugin.js" "$hermes_home/desktop-plugins/lobby/plugin.js"
echo "   $hermes_home/desktop-plugins/lobby/plugin.js"

echo "== install Hermes web dashboard plugin"
mkdir -p "$hermes_home/plugins/lobby/dashboard/dist"
cp "$here/hermes/dashboard/manifest.json" "$hermes_home/plugins/lobby/dashboard/manifest.json"
cp "$here/hermes/dashboard/dist/index.js" "$hermes_home/plugins/lobby/dashboard/dist/index.js"
echo "   $hermes_home/plugins/lobby/dashboard/"

echo "== systemd --user service"
mkdir -p "$unit_dir"
if [ "$prefix" = "$HOME/.local" ]; then
  exec_start="%h/.local/bin/lobby-hub --bind 0.0.0.0 --port $port"
else
  exec_start="$prefix/bin/lobby-hub --bind 0.0.0.0 --port $port"
fi
cat > "$unit_dir/lobby-hub.service" <<EOF
[Unit]
Description=Lobby Group hub (Rust HTTP server on :$port)
After=network-online.target

[Service]
Type=simple
ExecStart=$exec_start
Restart=on-failure
RestartSec=2

[Install]
WantedBy=default.target
EOF
echo "   $unit_dir/lobby-hub.service"

if command -v systemctl >/dev/null 2>&1; then
  systemctl --user daemon-reload >/dev/null 2>&1 || true
  systemctl --user enable lobby-hub.service >/dev/null 2>&1 || true
  systemctl --user restart lobby-hub.service >/dev/null 2>&1 || true
  if command -v curl >/dev/null 2>&1; then
    i=0
    while [ "$i" -lt 10 ]; do
      if curl -fsS "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
        break
      fi
      i=$((i + 1))
      sleep 0.3
    done
    if curl -fsS "http://127.0.0.1:$port/health" >/dev/null 2>&1; then
      echo "   service healthy on http://127.0.0.1:$port/health"
    else
      echo "   service not responding yet: systemctl --user status lobby-hub.service" >&2
    fi
  fi
else
  echo "   systemctl not found: start $prefix/bin/lobby-hub --bind 0.0.0.0 --port $port manually" >&2
fi

echo
echo "Lobby Group hub installed (port $port)."
echo "  Local:   http://127.0.0.1:$port/"
lan_ip=$(hostname -I 2>/dev/null | awk '{print $1}' || true)
if [ -n "${lan_ip:-}" ]; then
  echo "  LAN:     http://$lan_ip:$port/"
fi
if command -v tailscale >/dev/null 2>&1; then
  ts_ip=$(tailscale ip -4 2>/dev/null | head -n 1 || true)
  if [ -n "${ts_ip:-}" ]; then
    echo "  Tailscale: http://$ts_ip:$port/"
  fi
fi
echo "  Health:  http://127.0.0.1:$port/health"
echo
echo "Next:"
echo "  - Hermes desktop: reload desktop plugins (⌘K → Reload desktop plugins) → sidebar 'Lobby'."
echo "  - Web dashboard: reload the page → tab 'Lobby' (after Kanban)."
echo "  - After changing the server or its systemd unit: systemctl --user restart lobby-hub.service"
echo "  - The server calls the installed 'lobby group ask'; build lobby-multiplayer-rs if /health says"
echo "    lobby_group_available=false."
