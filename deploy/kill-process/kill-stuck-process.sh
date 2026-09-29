#!/usr/bin/env bash
# Kills one process by PID, run as root via kill-process@<pid>.service.
# That unit is only startable by the "resourcewatch" service user, gated by
# polkit to numeric-PID instances only (see 51-resourcewatch-kill-process.rules)
# — the same start-only-specific-units bridge used for fan mode switching.
#
# Safety, since this runs as root and the caller is an unprivileged daemon
# reachable over HTTP (localhost-only, but still):
#   - only ever signals a process owned by TARGET_USER (the desktop user)
#   - refuses pid 1 and a hardcoded deny-list of critical system daemons,
#     even though those wouldn't normally run under TARGET_USER anyway
#   - TERM first, KILL only if it's still alive after a short wait
set -euo pipefail

TARGET_USER="framma"
DENY_NAMES=(systemd sshd Xorg gdm gdm3 gnome-shell NetworkManager dbus-daemon polkitd cron resourcewatch resourcewatch-gpu-clients)

pid="${1:?usage: kill-stuck-process.sh <pid>}"
[[ "$pid" =~ ^[0-9]+$ ]] || { echo "invalid pid: $pid" >&2; exit 1; }
[[ "$pid" != "1" ]] || { echo "refusing to kill pid 1" >&2; exit 1; }

proc_dir="/proc/$pid"
if [[ ! -d "$proc_dir" ]]; then
  echo "pid $pid not found (already exited?)" >&2
  exit 0
fi

owner="$(stat -c '%U' "$proc_dir")"
if [[ "$owner" != "$TARGET_USER" ]]; then
  echo "refusing: pid $pid is owned by '$owner', not '$TARGET_USER'" >&2
  exit 1
fi

comm="$(cat "$proc_dir/comm" 2>/dev/null || echo "")"
for deny in "${DENY_NAMES[@]}"; do
  if [[ "$comm" == "$deny" ]]; then
    echo "refusing: pid $pid ($comm) is in the deny-list" >&2
    exit 1
  fi
done

kill -TERM "$pid" 2>/dev/null || true
for _ in $(seq 1 10); do
  [[ -d "$proc_dir" ]] || exit 0
  sleep 0.2
done
kill -KILL "$pid" 2>/dev/null || true
exit 0
