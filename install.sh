#!/bin/sh
set -e
[ "$(id -u)" -eq 0 ] || { echo "Run with sudo."; exit 1; }
BIN="${1:-}"
if [ -z "$BIN" ]; then
  if [ -f ./target/release/pc-discord-monitor ]; then
    BIN=./target/release/pc-discord-monitor
  else
    BIN=./pc-discord-monitor
  fi
fi
[ -f "$BIN" ] || { echo "Binary not found: $BIN"; exit 1; }

install -m 755 "$BIN" /usr/local/bin/pc-discord-monitor
mkdir -p /etc/pc-discord-monitor
if [ ! -f /etc/pc-discord-monitor/config.toml ]; then
  /usr/local/bin/pc-discord-monitor --config /etc/pc-discord-monitor/config.toml setup
fi
install -m 644 "$(dirname "$0")/pc-discord-monitor.service" /etc/systemd/system/pc-discord-monitor.service
systemctl daemon-reload
systemctl enable --now pc-discord-monitor
echo "Done. Status: systemctl status pc-discord-monitor"
echo "Logs:   journalctl -u pc-discord-monitor -f"
