#!/usr/bin/env bash
# Adds a Start/Stop card to the dashboard for one systemd *user* service.
# Installs a template unit that runs "systemctl --user start|stop <unit>" as
# that user, and a polkit rule letting the "resourcewatch" user start only
# those two instances.
#
# Usage: sudo ./deploy/user-service/install.sh <user> <unit> <label>
#   e.g. sudo ./deploy/user-service/install.sh alice llm.service "Local LLM"
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "error: needs root. Re-run with sudo" >&2
  exit 1
fi
if [[ $# -ne 3 ]]; then
  echo "usage: $0 <user> <unit> <label>" >&2
  exit 1
fi

user="$1" unit="$2" label="$3"
[[ "$unit" == *.service ]] || unit="$unit.service"
[[ "$unit" =~ ^[A-Za-z0-9_.@-]+$ ]] || { echo "error: bad unit name" >&2; exit 1; }
[[ "$label" =~ ^[A-Za-z0-9\ _.-]+$ ]] || { echo "error: bad label" >&2; exit 1; }
uid="$(id -u "$user")"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

install -d -m 0755 /etc/resourcewatch
printf '{"label":"%s","unit":"%s","uid":%s}\n' "$label" "$unit" "$uid" > /etc/resourcewatch/service.json
chmod 0644 /etc/resourcewatch/service.json

cat > /etc/systemd/system/rw-service@.service <<UNIT
[Unit]
Description=ResourceWatch: %i $unit for $user

[Service]
Type=oneshot
ExecStart=/usr/sbin/runuser -u $user -- env XDG_RUNTIME_DIR=/run/user/$uid systemctl --user --no-block %i $unit
UNIT

install -m 0644 "$HERE/52-resourcewatch-user-service.rules" /etc/polkit-1/rules.d/52-resourcewatch-user-service.rules
systemctl daemon-reload

echo "service control installed for $unit. Restart resourcewatch to show it."
