#!/usr/bin/env bash
# Adds a Game Mode switch to the dashboard that runs the user's own
# gamemode-on and gamemode-off commands (in ~/.local/bin).
# Installs a template unit that runs them as that user, a polkit rule letting
# the "resourcewatch" user start only those two instances, and lets
# ResourceWatch read the state the commands leave in ~/.local/state/gamemode.
#
# Usage: sudo ./deploy/gamemode/install.sh <user>
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "error: needs root. Re-run with sudo" >&2
  exit 1
fi
if [[ $# -ne 1 ]]; then
  echo "usage: $0 <user>" >&2
  exit 1
fi

user="$1"
uid="$(id -u "$user")"
home="$(getent passwd "$user" | cut -d: -f6)"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
state="$home/.local/state/gamemode"

for cmd in gamemode-on gamemode-off; do
  [[ -x "$home/.local/bin/$cmd" ]] || { echo "error: $home/.local/bin/$cmd not found" >&2; exit 1; }
done

runuser -u "$user" -- mkdir -p "$state"

install -d -m 0755 /etc/resourcewatch /usr/local/libexec
printf '{"user":"%s","uid":%s,"state_dir":"%s"}\n' "$user" "$uid" "$state" > /etc/resourcewatch/gamemode.json
chmod 0644 /etc/resourcewatch/gamemode.json
install -m 0755 "$HERE/rw-gamemode" /usr/local/libexec/rw-gamemode

cat > /etc/systemd/system/rw-gamemode@.service <<UNIT
[Unit]
Description=ResourceWatch: gamemode-%i for $user

[Service]
Type=oneshot
ExecStart=/usr/local/libexec/rw-gamemode %i
UNIT

# ProtectHome=tmpfs hides the home folder as before, except for the one state folder.
install -d -m 0755 /etc/systemd/system/resourcewatch.service.d
cat > /etc/systemd/system/resourcewatch.service.d/gamemode.conf <<UNIT
[Service]
ProtectHome=tmpfs
BindReadOnlyPaths=$state
UNIT

install -m 0644 "$HERE/53-resourcewatch-gamemode.rules" /etc/polkit-1/rules.d/53-resourcewatch-gamemode.rules
systemctl daemon-reload

echo "Game Mode switch installed. Restart resourcewatch to show it."
