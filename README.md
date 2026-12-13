[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)
# PC Discord Monitor

Sends CPU temperature, CPU power (watts), load, RAM, disk and uptime to a Discord webhook, with alerts when thresholds are exceeded. One codebase for Windows and Linux.

| | Windows | Linux |
|---|---|---|
| Interface | Window (no arguments) or CLI | CLI |
| Temperature | Core Temp or LibreHardwareMonitor | hwmon (coretemp, k10temp, zenpower, ARM) |
| Power | Core Temp or LibreHardwareMonitor | Intel RAPL (needs root) |

## Windows
1. Run Core Temp (or LibreHardwareMonitor with its Remote Web Server enabled).
2. Run `pc-discord-monitor.exe`, paste the webhook URL, click Send test, then Start monitoring.

## Linux
    cargo build --release
    sudo ./target/release/pc-discord-monitor sensors
    sudo ./target/release/pc-discord-monitor setup
    sudo ./target/release/pc-discord-monitor run

Install as a systemd service:

    chmod +x install.sh
    sudo ./install.sh

Logs: `journalctl -u pc-discord-monitor -f`


