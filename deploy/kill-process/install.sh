#!/usr/bin/env bash
# Installs the "kill a stuck process" bridge used by the dashboard's
# "Identified Stuck" panel: a root helper script, a kill-process@ template
# unit, and a polkit rule letting the "resourcewatch" user start only
# numeric instances of it.
#
# Usage: sudo ./deploy/kill-process/install.sh
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "error: needs root. Re-run with: sudo $0" >&2
  exit 1
fi

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

install -m 0755 "$HERE/kill-stuck-process.sh" /usr/local/bin/kill-stuck-process.sh
install -m 0644 "$HERE/kill-process@.service" /etc/systemd/system/kill-process@.service
install -m 0644 "$HERE/51-resourcewatch-kill-process.rules" /etc/polkit-1/rules.d/51-resourcewatch-kill-process.rules

systemctl daemon-reload

echo "kill-process bridge installed"
