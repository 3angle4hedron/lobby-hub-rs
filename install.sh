#!/bin/sh
# Install lobby-hub: build the Rust server, install ~/.local/bin/lobby-hub, write and
# enable the systemd --user service `lobby-hub.service` on 0.0.0.0:8790, and install the
# Lobotomy desktop plugin + web dashboard plugin. Safe to run again.
#
# PREFIX overrides ~/.local; LOBOTOMY_PLUGIN_HOME overrides ~/.lobotomy for the plugin copies
# (defaults to ~/.lobotomy: the desktop app root, not a profile folder); XDG_CONFIG_HOME
# overrides ~/.config.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
lobotomy_home=${LOBOTOMY_PLUGIN_HOME:-$HOME/.lobotomy}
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

echo "== install Lobotomy plugin"
plugin_src="$here/hermes"
plugin_dst="$lobotomy_home/plugins/lobby"
mkdir -p "$plugin_dst/dashboard/dist" "$plugin_dst/desktop" "$lobotomy_home/desktop-plugins/lobby"
cp "$plugin_src/plugin.yaml" "$plugin_dst/"
install -m644 "$plugin_src/__init__.py.in" "$plugin_dst/__init__.py"
cp "$plugin_src/dashboard/manifest.json" "$plugin_dst/dashboard/"
install -m644 "$plugin_src/dashboard/plugin_api.py.in" "$plugin_dst/dashboard/plugin_api.py"
cp "$plugin_src/dashboard/dist/index.js" "$plugin_dst/dashboard/dist/index.js"
cp "$plugin_src/desktop/plugin.js" "$plugin_dst/desktop/plugin.js"
cp "$plugin_src/desktop/plugin.js" "$lobotomy_home/desktop-plugins/lobby/plugin.js"
for pdir in "$lobotomy_home"/profiles/*/plugins; do
  [ -d "$(dirname "$pdir")" ] || continue
  mkdir -p "$pdir/lobby/dashboard/dist" "$pdir/lobby/desktop"
  cp "$plugin_src/plugin.yaml" "$pdir/lobby/"
  install -m644 "$plugin_src/__init__.py.in" "$pdir/lobby/__init__.py"
  cp "$plugin_src/dashboard/manifest.json" "$pdir/lobby/dashboard/"
  install -m644 "$plugin_src/dashboard/plugin_api.py.in" "$pdir/lobby/dashboard/plugin_api.py"
  cp "$plugin_src/dashboard/dist/index.js" "$pdir/lobby/dashboard/dist/index.js"
  cp "$plugin_src/desktop/plugin.js" "$pdir/lobby/desktop/plugin.js"
done
echo "   $plugin_dst (+ desktop-plugins/lobby)"
if command -v lobotomy >/dev/null 2>&1; then
  LOBOTOMY_HOME="$lobotomy_home" lobotomy plugins enable lobby >/dev/null 2>&1 || true
fi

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
echo "Lobby installed (plugin inside the official Lobotomy desktop & phone apps)."
echo "  Plugin:  $plugin_dst (source: hermes/) + desktop-plugins/lobby/plugin.js"
echo "  Health:  http://127.0.0.1:$port/health"
echo
echo "Next:"
echo "  - Restart Lobotomy desktop / gateway so it reloads plugins, then open the in-app Lobby tab."
echo "  - The plugin backend calls the installed 'lobby group ask' binary; no external browser page is needed."
