#!/usr/bin/env node
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { z } from "zod";

const BASE_URL = process.env.RESOURCEWATCH_URL || "http://localhost:10001";

async function fetchJson(path) {
  const res = await fetch(`${BASE_URL}${path}`, { signal: AbortSignal.timeout(5000) });
  if (!res.ok) {
    throw new Error(`ResourceWatch ${path} returned HTTP ${res.status}`);
  }
  return res.json();
}

function fmtBytes(n) {
  if (n == null) return "n/a";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = n, i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v.toFixed(1)} ${units[i]}`;
}

function fmtRate(n) {
  if (n == null) return "n/a";
  return `${fmtBytes(n)}/s`;
}

function buildReport(snapshot, fans) {
  const lines = [];
  lines.push(`# System report (live snapshot)`);
  lines.push("");

  lines.push(`## CPU`);
  lines.push(`- Usage: ${snapshot.cpu.usage_pct.toFixed(1)}%`);
  lines.push(`- Temp: ${snapshot.cpu.temp_c ?? "n/a"}°C`);
  lines.push(`- Cores: ${snapshot.cpu.per_core.length}`);
  lines.push("");

  lines.push(`## Memory`);
  if (snapshot.ram) {
    const usedPct = (snapshot.ram.used_bytes / snapshot.ram.total_bytes) * 100;
    lines.push(`- RAM: ${fmtBytes(snapshot.ram.used_bytes)} / ${fmtBytes(snapshot.ram.total_bytes)} (${usedPct.toFixed(1)}%)`);
    if (snapshot.ram.swap_total_bytes) {
      lines.push(`- Swap: ${fmtBytes(snapshot.ram.swap_used_bytes)} / ${fmtBytes(snapshot.ram.swap_total_bytes)}`);
    }
  }
  lines.push("");

  if (snapshot.gpu?.available) {
    lines.push(`## GPU`);
    lines.push(`- ${snapshot.gpu.name}`);
    lines.push(`- Util: ${snapshot.gpu.util_pct}% | Temp: ${snapshot.gpu.temp_c}°C | Power: ${snapshot.gpu.power_w?.toFixed(1)}W`);
    lines.push(`- VRAM: ${fmtBytes(snapshot.gpu.mem_used_bytes)} / ${fmtBytes(snapshot.gpu.mem_total_bytes)}`);
    lines.push("");
  }

  if (snapshot.storage?.mounts?.length) {
    lines.push(`## Storage`);
    for (const m of snapshot.storage.mounts) {
      lines.push(`- ${m.mount_point}: ${fmtBytes(m.used_bytes)} / ${fmtBytes(m.total_bytes)} (${m.pct.toFixed(1)}%)`);
    }
    lines.push("");
  }

  if (snapshot.disk_io) {
    lines.push(`## Disk I/O`);
    lines.push(`- Read: ${fmtRate(snapshot.disk_io.read_bytes_per_sec)} | Write: ${fmtRate(snapshot.disk_io.write_bytes_per_sec)}`);
    lines.push("");
  }

  if (snapshot.network?.interfaces?.length) {
    const active = snapshot.network.interfaces
      .filter(i => i.rx_bytes_per_sec > 0 || i.tx_bytes_per_sec > 0)
      .sort((a, b) => (b.rx_bytes_per_sec + b.tx_bytes_per_sec) - (a.rx_bytes_per_sec + a.tx_bytes_per_sec))
      .slice(0, 5);
    if (active.length) {
      lines.push(`## Network (active interfaces)`);
      for (const i of active) {
        lines.push(`- ${i.name}: down ${fmtRate(i.rx_bytes_per_sec)} up ${fmtRate(i.tx_bytes_per_sec)}`);
      }
      lines.push("");
    }
  }

  if (fans?.available) {
    lines.push(`## Fans`);
    lines.push(`- Mode: ${fans.control_mode}${fans.platform_profile ? ` (profile: ${fans.platform_profile})` : ""}`);
    for (const f of fans.fans) {
      lines.push(`- ${f.label}: ${f.rpm} RPM`);
    }
    lines.push("");
  }

  if (snapshot.processes?.top_cpu?.length) {
    lines.push(`## Top processes (by CPU)`);
    for (const p of snapshot.processes.top_cpu.slice(0, 5)) {
      lines.push(`- ${p.name} (pid ${p.pid}) - CPU ${p.cpu_pct?.toFixed(1)}% | RAM ${fmtBytes(p.mem_bytes)}`);
    }
    lines.push("");
  }

  return lines.join("\n");
}

const server = new McpServer({
  name: "resourcewatch",
  version: "1.0.0",
});

server.registerTool(
  "get_system_report",
  {
    title: "Get system report",
    description:
      "Pull a fresh, human-readable system health report (CPU, RAM, GPU, disk, network, fans, top processes) from the local ResourceWatch monitor. One-shot on-demand call, not a live stream.",
    inputSchema: {},
  },
  async () => {
    const [snapshot, fans] = await Promise.all([
      fetchJson("/api/snapshot"),
      fetchJson("/api/fans").catch(() => null),
    ]);
    return {
      content: [{ type: "text", text: buildReport(snapshot, fans) }],
    };
  }
);

server.registerTool(
  "get_system_snapshot_raw",
  {
    title: "Get raw system snapshot (JSON)",
    description:
      "Fetch the latest raw metric snapshot from ResourceWatch as JSON, for callers that need exact numeric fields rather than a formatted report.",
    inputSchema: {},
  },
  async () => {
    const snapshot = await fetchJson("/api/snapshot");
    return {
      content: [{ type: "text", text: JSON.stringify(snapshot, null, 2) }],
    };
  }
);

server.registerTool(
  "get_metric_history",
  {
    title: "Get metric history",
    description:
      "Query historical time-series data for one metric family from ResourceWatch's local SQLite-backed history.",
    inputSchema: {
      metric: z
        .enum(["cpu", "ram", "gpu", "network", "diskio", "storage", "temperature"])
        .describe("Which metric family to query"),
      range: z
        .enum(["15m", "1h", "6h", "24h", "3d"])
        .optional()
        .describe("Relative time range (default 1h). Ignored if from/to are set."),
      mount: z.string().optional().describe("Filter storage metric to one mount point"),
      iface: z.string().optional().describe("Filter network metric to one interface"),
    },
  },
  async ({ metric, range, mount, iface }) => {
    const params = new URLSearchParams({ metric });
    if (range) params.set("range", range);
    if (mount) params.set("mount", mount);
    if (iface) params.set("iface", iface);
    const data = await fetchJson(`/api/history?${params.toString()}`);
    return {
      content: [{ type: "text", text: JSON.stringify(data, null, 2) }],
    };
  }
);

server.registerTool(
  "get_fan_status",
  {
    title: "Get fan status",
    description:
      "Fan RPM, control mode, and the firmware fan curve table from ResourceWatch (sysfs is re-scanned live on each call).",
    inputSchema: {},
  },
  async () => {
    const data = await fetchJson("/api/fans");
    return {
      content: [{ type: "text", text: JSON.stringify(data, null, 2) }],
    };
  }
);

const transport = new StdioServerTransport();
await server.connect(transport);
