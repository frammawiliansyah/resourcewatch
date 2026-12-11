<div align="center">

# ResourceWatch

**Real-time system resource monitoring with a single-binary web dashboard.**

Rust + Axum backend streaming live CPU, RAM, GPU, disk, network and temperature
metrics over WebSocket to a React dashboard, with persistent history in
SQLite and zero external services.

[![CI](https://github.com/frammawiliansyah/resourcewatch/actions/workflows/ci.yml/badge.svg)](https://github.com/frammawiliansyah/resourcewatch/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2024_edition-orange.svg)](https://www.rust-lang.org/)

</div>

---

## Why ResourceWatch

Most monitoring stacks want a time-series database, an agent, and a dashboard
service. ResourceWatch is one ~7 MB binary that serves its own dashboard and
writes history to a local SQLite file.

- **No dependencies to operate**: no Prometheus, no Grafana, no Docker required.
- **One port, one process**: the release binary serves the REST API, the
  WebSocket stream, and the compiled frontend together.
- **Degrades gracefully**: missing GPU or sensors are reported as
  unavailable rather than crashing the service.
- **Honest resource usage**: an idle collector tick is cheap enough to run
  continuously on a laptop or a small VPS.

## Features

| | |
|---|---|
| **Live streaming** | WebSocket (`/ws`) push on every collector tick (default 1s) |
| **CPU** | Aggregate + per-core utilisation, package temperature |
| **Memory** | RAM and swap used/total/available |
| **GPU** | NVIDIA via NVML: utilisation, VRAM, temperature, power draw, fan, per-process usage; optional Intel iGPU per-process usage |
| **Storage** | Per-mount capacity and usage |
| **Disk I/O** | Read/write throughput per second |
| **Network** | Per-interface RX/TX throughput |
| **Fans** | Fan RPM per sensor, control mode, firmware fan curve, and optional Auto/50%/75%/100% fan modes on ASUS laptops |
| **Processes** | Top processes by CPU and memory |
| **History** | SQLite-backed range queries with configurable retention |

## Requirements

- **Rust** toolchain (2024 edition), install via [rustup](https://rustup.rs)
- **Node.js** v18+ and npm
- **Linux** (primary target) or **macOS**
- *Optional:* NVIDIA driver for GPU metrics; `lm-sensors` on Linux for
  temperature readings; `hwmon` fan sensors for fan RPM, which most laptops
  expose and most desktops and VMs do not

---

## Quick start

```bash
git clone https://github.com/frammawiliansyah/resourcewatch.git
cd resourcewatch
sudo ./deploy/install.sh          # Linux
# ./deploy/install.sh             # macOS, no sudo
```

The installer checks prerequisites, builds the binary and frontend, installs
them, and registers a background service that starts on boot. When it finishes,
open **http://localhost:8090**.

### Installer options

```bash
./deploy/install.sh --port 10001            # listen on a different port
./deploy/install.sh --prefix /srv/rw        # custom install directory
./deploy/install.sh --no-service            # build and install files only
./deploy/install.sh --uninstall             # stop and remove the service
```

| Platform | Service | Install prefix |
|---|---|---|
| Linux | systemd unit `resourcewatch`, dedicated unprivileged user | `/opt/resourcewatch` |
| macOS | launchd agent `io.resourcewatch.agent` (per-user, no root) | `~/.local/share/resourcewatch` |

Re-running the installer upgrades an existing installation. Your `config.toml`
is never overwritten. The new defaults are written to `config.toml.new`.

### Managing the service

<details>
<summary><b>Linux (systemd)</b></summary>

```bash
sudo systemctl status resourcewatch
sudo systemctl restart resourcewatch
sudo systemctl stop resourcewatch
journalctl -u resourcewatch -f
```
</details>

<details>
<summary><b>macOS (launchd)</b></summary>

```bash
launchctl list | grep io.resourcewatch.agent
launchctl kickstart -k "gui/$UID/io.resourcewatch.agent"   # restart
launchctl unload ~/Library/LaunchAgents/io.resourcewatch.agent.plist
tail -f ~/.local/share/resourcewatch/logs/resourcewatch.log
```
</details>

---

## Configuration

Settings resolve in order of increasing precedence:
**built-in defaults, then `config.toml`, then environment variables**.

```toml
[server]
bind_addr = "0.0.0.0"        # use "127.0.0.1" to restrict to localhost
port = 8090

[polling]
poll_interval_ms = 1000      # live metric tick rate
history_interval_secs = 10   # how often a snapshot is persisted

[retention]
retention_days = 3           # history older than this is deleted
cleanup_interval_secs = 3600 # how often the cleanup worker runs

[database]
path = "data/history.db"

[frontend]
static_dir = "frontend/dist"
```

Every setting has an environment variable override, which is what the systemd
unit and launchd agent use:

| Variable | Overrides | Default |
|---|---|---|
| `RW_CONFIG_PATH` | Path to the config file itself | `config.toml` |
| `RW_BIND_ADDR` | `server.bind_addr` | `0.0.0.0` |
| `RW_PORT` | `server.port` | `8090` |
| `RW_POLL_INTERVAL_MS` | `polling.poll_interval_ms` | `1000` |
| `RW_HISTORY_INTERVAL_SECS` | `polling.history_interval_secs` | `10` |
| `RW_RETENTION_DAYS` | `retention.retention_days` | `3` |
| `RW_CLEANUP_INTERVAL_SECS` | `retention.cleanup_interval_secs` | `3600` |
| `RW_DB_PATH` | `database.path` | `data/history.db` |
| `RW_STATIC_DIR` | `frontend.static_dir` | `frontend/dist` |
| `RUST_LOG` | Log verbosity (`error`/`warn`/`info`/`debug`/`trace`) | `info` |

> [!WARNING]
> ResourceWatch has **no built-in authentication** and exposes process names and
> hardware details. The default `bind_addr` listens on all interfaces. On any
> untrusted network, bind to `127.0.0.1`, or place it behind a reverse proxy
> that handles TLS and auth. See [SECURITY.md](SECURITY.md).

---

## API reference

| Endpoint | Method | Description |
|---|---|---|
| `/api/health` | `GET` | Status, version, uptime in seconds |
| `/api/config` | `GET` | Effective runtime config and GPU availability |
| `/api/snapshot` | `GET` | Latest full metric snapshot |
| `/api/fans` | `GET` | Fan RPM, control mode, and firmware fan curve tables |
| `/api/fans/mode` | `POST` | Switch fan mode (`auto`, `50`, `75`, `100`), localhost only, see [fan control](#fan-control-asus-laptops) |
| `/api/history` | `GET` | Historical series, see parameters below |
| `/ws` | `WS` | Live snapshot stream, one JSON message per tick |

### `GET /api/history`

| Parameter | Required | Description |
|---|---|---|
| `metric` | yes | `cpu`, `ram`, `gpu`, `network`, `diskio`, `storage`, `temperature` |
| `range` | no | `15m`, `1h`, `6h`, `24h`, `3d` (default `1h`) |
| `from` / `to` | no | Explicit Unix millisecond bounds; overrides `range` |
| `mount` | no | Filter `storage` to a specific mount point |
| `iface` | no | Filter `network` to a specific interface |

```bash
curl 'http://localhost:8090/api/history?metric=cpu&range=6h'
curl 'http://localhost:8090/api/history?metric=storage&mount=/'
```

Requesting `metric=storage` without `mount` returns the list of available mount
points instead of a series.

### `GET /api/fans`

Fan RPM also rides along in every snapshot and WebSocket message, so the
dashboard updates it live. This endpoint adds the firmware fan curve, which is
static configuration rather than a per-tick reading.

```bash
curl http://localhost:8090/api/fans
```

```json
{
  "available": true,
  "control_mode": "custom curve",
  "platform_profile": "performance",
  "mode": "auto",
  "fans": [{ "label": "cpu_fan", "rpm": 5300 }],
  "curves": [
    {
      "label": "cpu_fan",
      "enabled": true,
      "points": [{ "temp_c": 70, "pwm": 240, "pct": 94 }]
    }
  ]
}
```

Sysfs is re-scanned on every request, so a curve changed from outside the
process shows up without a restart. `hwmon` nodes are matched by driver name
rather than by index, because index assignment follows probe order and can
change between boots.

### Fan control (ASUS laptops)

On ASUS laptops using the `asus-wmi` custom fan curve driver, the dashboard's
**Temperature & Fans** card can switch between four fan modes:

| Mode | Behaviour |
|---|---|
| `auto` | Temperature-driven curve, defined in `deploy/fan-control/apply-fan-curve.sh` |
| `50` / `75` / `100` | Flat PWM duty at that percentage, regardless of temperature |

ResourceWatch runs unprivileged and can't write sysfs, so the writes are done
by a small root helper installed separately:

```bash
sudo ./deploy/fan-control/install.sh
```

It installs:

- `apply-fan-curve.service`: applies the saved mode at boot, and re-applies it
  within 2 seconds whenever the firmware resets the custom curve. Any
  `platform_profile` write does that, e.g. TLP on an AC/battery switch or Fn+F5.
- `fan-mode@.service`: a one-shot unit that saves and applies a mode.
- A polkit rule letting the `resourcewatch` user start only
  `fan-mode@{auto,50,75,100}.service`.

The chosen mode persists across reboots in `/var/lib/fan-curve/mode`.
`POST /api/fans/mode` is only honoured for requests made on the machine itself
(loopback peer, `localhost` Host header, no Cloudflare headers), so a dashboard
reachable over the LAN or published through a tunnel stays read-only.

```bash
curl -X POST http://localhost:8090/api/fans/mode \
  -H 'Content-Type: application/json' -d '{"mode":"75"}'
```

Fans take up to ~30 seconds to spin down after switching to a lower mode. A
flat duty doesn't cap temperature: under sustained load the CPU throttles
instead.

### Per-process GPU usage

The GPU card lists which processes are using each GPU, so you can confirm a
game really runs on the discrete card:

- **NVIDIA**: read through NVML by the service itself (per-process 3D/compute
  utilisation and VRAM). A game offloaded with `__NV_PRIME_RENDER_OFFLOAD=1`
  shows up here.
- **Intel**: per-client DRM usage lives in `/proc/<pid>/fdinfo`, which an
  unprivileged service can't read for other users' processes, so an optional
  helper publishes it instead:

```bash
cargo build --release
sudo ./deploy/gpu-clients/install.sh
```

The helper (`resourcewatch-gpu-clients.service`) keeps only `CAP_SYS_PTRACE`
and `CAP_DAC_READ_SEARCH`, has no network, and rewrites
`/run/resourcewatch-gpu/intel-clients.json` every 2 seconds. Only the `i915`
driver is supported. Both lists ride along in every snapshot as
`gpu.processes` and `intel_gpu.processes`.

---

## Development

```bash
./scripts/dev.sh start     # backend :8090 + Vite HMR :5173
./scripts/dev.sh logs      # tail both processes
./scripts/dev.sh status
./scripts/dev.sh stop
```

Open **http://localhost:5173**. Vite proxies `/api` and `/ws` to the backend,
so the frontend hot-reloads against live metrics.

<details>
<summary>Manual setup</summary>

```bash
cargo run                                   # backend
cd frontend && npm install && npm run dev   # frontend
```
</details>

### Production build without the installer

`scripts/prod.sh` builds and runs the release binary directly. If the systemd
unit is installed it transparently delegates to `systemctl`.

```bash
./scripts/prod.sh build
./scripts/prod.sh start -p 10001
./scripts/prod.sh status
./scripts/prod.sh logs
./scripts/prod.sh stop
```

---

## Architecture

```mermaid
flowchart LR
    HW[Hardware<br/>procfs / sysfs / sysinfo / NVML] --> C[Collector<br/>tick every poll_interval_ms]
    C --> W[watch channel]
    C --> M[mpsc channel]
    W --> WS["/ws<br/>WebSocket fan-out"]
    W --> S["/api/snapshot"]
    M --> R[Retention worker]
    R --> DB[(SQLite<br/>history.db)]
    DB --> H["/api/history"]
    WS --> UI[React dashboard]
    S --> UI
    H --> UI
```

A single collector task polls the hardware and publishes each snapshot to a
`watch` channel, so any number of WebSocket clients share one collection pass.
Every *n*th snapshot is forwarded to the retention worker, which writes it to
SQLite and periodically prunes rows past the retention window.

### Project layout

```
resourcewatch/
├── src/
│   ├── api/            # REST handlers + WebSocket stream
│   ├── bin/            # resourcewatch-gpu-clients helper binary
│   ├── db/             # SQLite schema, inserts, history queries
│   ├── metrics/        # One collector module per metric family
│   ├── config.rs       # Config file + env override resolution
│   ├── retention.rs    # History writer & cleanup worker
│   └── main.rs
├── frontend/           # React 19 + TypeScript + Vite + Tailwind v4
├── deploy/
│   ├── install.sh      # One-time cross-platform setup
│   ├── fan-control/    # Optional ASUS fan-mode helper (root guard + polkit)
│   ├── gamemode/       # Optional Game Mode switch (user unit + polkit)
│   ├── gpu-clients/    # Optional Intel per-process GPU usage reader
│   ├── systemd/        # Linux service unit
│   └── launchd/        # macOS agent template
├── scripts/
│   ├── dev.sh          # Dev runner (backend + Vite HMR)
│   └── prod.sh         # Production build & process management
└── config.toml
```

### Tech stack

**Backend**: Rust 2024, Tokio, Axum, sysinfo, nvml-wrapper, rusqlite (bundled
SQLite), tower-http
**Frontend**: React 19, TypeScript, Vite, Tailwind CSS v4, uPlot, Lucide

---

## Troubleshooting

<details>
<summary><b>GPU metrics show as unavailable</b></summary>

NVML only supports NVIDIA GPUs. Verify the driver works with `nvidia-smi`. If
that succeeds but the service still reports no GPU, the dedicated
`resourcewatch` user likely cannot read `/dev/nvidia*`. Check ownership with
`ls -l /dev/nvidia0` and uncomment `SupplementaryGroups=video` in
`/etc/systemd/system/resourcewatch.service`, then
`sudo systemctl daemon-reload && sudo systemctl restart resourcewatch`.
</details>

<details>
<summary><b>No temperature readings</b></summary>

On Linux install and configure `lm-sensors` (`sudo apt install lm-sensors &&
sudo sensors-detect`). Inside containers and most VMs no sensors are exposed at
all. macOS does not expose CPU temperature without elevated privileges.
</details>

<details>
<summary><b>Temperature & Fans card shows no fan sensors</b></summary>

Fan RPM is read from `/sys/class/hwmon`. Check what your machine exposes with
`grep . /sys/class/hwmon/*/fan*_input`. Laptops usually expose fans through a
vendor driver, desktops often need `lm-sensors` with a superio driver such as
`nct6775` loaded, and most VMs expose nothing at all. The Fan Curve card only
shows curves when the firmware also exposes `pwmN_auto_pointM_*` files,
which is common on ASUS laptops and uncommon elsewhere.
</details>

<details>
<summary><b>Fan mode buttons are missing or disabled</b></summary>

The buttons only appear once `deploy/fan-control/install.sh` has run (they read
`/var/lib/fan-curve/mode`), and they're disabled unless the dashboard is opened
via `localhost`. If clicking a mode shows an error, check
`journalctl -u apply-fan-curve -u 'fan-mode@*'` and that the polkit rule exists
in `/etc/polkit-1/rules.d/`.
</details>

<details>
<summary><b>Port already in use</b></summary>

Reinstall with a different port (`sudo ./deploy/install.sh --port 10001`), or
set `Environment=RW_PORT=10001` in the unit file and restart.
</details>

<details>
<summary><b>The history API returns no points</b></summary>

Snapshots are only written every `history_interval_secs` (default 10s), so a
freshly started instance has nothing to return yet. Data older than
`retention_days` is deleted permanently.
</details>

---

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the
development workflow, the checks to run before a PR, and a walkthrough of adding
a new metric.

## License

[MIT](LICENSE) © Framma Wiliansyah

## Password for remote access

Without a password, anyone who can reach the port (your LAN, or the internet if you publish it through a tunnel) can see the dashboard. To require one for everything except `localhost`:

```bash
sudo install -d /etc/resourcewatch
echo "RW_REMOTE_PASSWORD=$(openssl rand -base64 18)" | sudo install -m 600 /dev/stdin /etc/resourcewatch/remote.env
sudo systemctl restart resourcewatch
```

The browser asks once; any user name works.

## Docker containers

On Linux with Docker's systemd cgroup driver, a table shows CPU and RAM per container. Names need the helper from `deploy/gpu-clients`; without it you see short ids.

## Start/Stop card for a user service

Show a button that starts and stops one systemd user service, such as a local LLM server (works from `localhost` only):

```bash
sudo ./deploy/user-service/install.sh "$USER" my-llm.service "Local LLM"
sudo systemctl restart resourcewatch
```

## Game Mode switch

A card with a button that runs your own `gamemode-on` and `gamemode-off` commands (in `~/.local/bin`) from the dashboard, for example to stop background containers before gaming and bring them back afterwards (works from `localhost` only). Turning it on runs `gamemode-on --heavy` and sets the fans to 100%; turning it off restores everything and sets the fans back to auto. The fan step needs the [fan control](#fan-control-asus-laptops) setup. The commands run in their own systemd unit, so ResourceWatch itself is never stopped by them. The card shows how many containers are stopped and stays right when you use the commands from a terminal too.

```bash
sudo ./deploy/gamemode/install.sh "$USER"
sudo systemctl restart resourcewatch
```

## MCP server

`mcp/` is a small [Model Context Protocol](https://modelcontextprotocol.io) server that lets an AI client read reports, snapshots, history and fan status from a running ResourceWatch.

```bash
cd mcp && npm ci
claude mcp add --scope user resourcewatch -- node "$PWD/server.js"
```

It connects to `http://localhost:10001` by default. Set `RESOURCEWATCH_URL` if yours listens elsewhere (the installer's default port is 8090).
