import { AlertTriangle, ListOrdered, Skull } from 'lucide-react'
import { useState } from 'react'
import { killProcess } from '../lib/api'
import { formatBytes, formatPct } from '../lib/format'
import type { Snapshot } from '../lib/types'

/** The backend enforces this; checking here just avoids offering a button it would reject. */
/** The backend sends this many rows; the table keeps the height of all of them. */
const ROWS = 8

const LOCAL_HOSTNAMES = new Set(['localhost', '127.0.0.1', '[::1]'])

export function ProcessesTable({ snapshot }: { snapshot: Snapshot }) {
  const [tab, setTab] = useState<'cpu' | 'mem'>('cpu')
  const rows = tab === 'cpu' ? snapshot.processes.top_cpu : snapshot.processes.top_mem

  return (
    <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-4">
      <div className="mb-3 flex items-center justify-between">
        <div className="flex items-center gap-2 text-[var(--text-muted)]">
          <ListOrdered size={16} strokeWidth={2} />
          <span className="text-xs font-medium uppercase tracking-wide">Top Processes</span>
        </div>
        <div className="flex gap-1 rounded-lg bg-[var(--surface-raised)] p-0.5 text-xs">
          {(['cpu', 'mem'] as const).map((key) => (
            <button
              key={key}
              type="button"
              onClick={() => setTab(key)}
              className={`rounded-md px-2.5 py-1 font-medium transition-colors ${
                tab === key
                  ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'text-[var(--text-muted)]'
              }`}
            >
              {key === 'cpu' ? 'CPU' : 'RAM'}
            </button>
          ))}
        </div>
      </div>

      <div className="overflow-x-auto">
        <table className="w-full min-w-[420px] table-fixed text-left text-sm">
          <colgroup>
            <col className="w-24" />
            <col />
            <col className="w-24" />
            <col className="w-20" />
          </colgroup>
          <thead>
            <tr className="text-xs text-[var(--text-muted)]">
              <th className="pb-2 pr-4 font-medium">PID</th>
              <th className="pb-2 pr-4 font-medium">Name</th>
              <th className="pb-2 pr-4 text-right font-medium">CPU</th>
              <th className="pb-2 text-right font-medium">RAM</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((p) => (
              <tr key={p.pid} className="h-[48px] border-t border-[var(--border)]">
                <td className="py-1.5 pr-4 text-[var(--text-muted)] tabular-nums">{p.pid}</td>
                <td className="min-w-0 py-1.5 pr-4">
                  <div className="h-5 truncate leading-5" title={p.name}>
                    {p.name}
                  </div>
                  <ProcessOrigin path={p.path} unit={p.unit} />
                </td>
                <td className="py-1.5 pr-4 text-right tabular-nums">{formatPct(p.cpu_pct, 1)}</td>
                <td className="py-1.5 text-right tabular-nums">{formatBytes(p.mem_bytes)}</td>
              </tr>
            ))}
            {Array.from({ length: Math.max(0, ROWS - rows.length) }, (_, i) => (
              <tr key={`empty-${i}`} className="h-[48px] border-t border-[var(--border)]" />
            ))}
          </tbody>
        </table>
      </div>

      <StuckProcesses snapshot={snapshot} />
    </div>
  )
}

/** The home folder is shortened so the useful end of a path stays visible. */
function shortPath(path: string): string {
  return path.replace(/^\/home\/[^/]+/, '~')
}

/** A long folder is cut in the middle so the file name stays readable. */
function PathLine({ path }: { path: string }) {
  const i = path.lastIndexOf('/')
  if (i <= 0) return <div className="truncate leading-[15px]">{path}</div>
  return (
    <div className="flex min-w-0">
      <span className="truncate">{path.slice(0, i)}</span>
      <span className="shrink-0">{path.slice(i)}</span>
    </div>
  )
}

/** Where a process comes from: its path (script or program) and the systemd unit. */
function ProcessOrigin({ path, unit }: { path: string | null; unit: string | null }) {
  // Always one line tall, so the card does not change height as the data changes. The unit is in the tooltip.
  const title = [path, unit].filter(Boolean).join('\n')
  return (
    <div className="h-[15px] overflow-hidden text-[11px] leading-[15px] text-[var(--text-muted)]" title={title}>
      {path && (
        <div className="h-[15px]">
          <PathLine path={shortPath(path)} />
        </div>
      )}
    </div>
  )
}

function StuckProcesses({ snapshot }: { snapshot: Snapshot }) {
  const stuck = snapshot.processes.stuck
  const [pendingPid, setPendingPid] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)

  const canKill = LOCAL_HOSTNAMES.has(window.location.hostname)

  const handleKill = (pid: number) => {
    setPendingPid(pid)
    setError(null)
    killProcess(pid)
      .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
      .finally(() => setPendingPid(null))
  }

  return (
    <div className="mt-4 border-t border-[var(--border)] pt-3">
      <div className="mb-2 flex items-center gap-2 text-[var(--text-muted)]">
        <AlertTriangle size={16} strokeWidth={2} />
        <span className="text-xs font-medium uppercase tracking-wide">Identified Stuck</span>
      </div>

      {stuck.length === 0 ? (
        <p className="text-xs text-[var(--text-muted)]">No stuck processes detected.</p>
      ) : (
        <ul className="flex flex-col gap-1.5">
          {stuck.map((p) => (
            <li
              key={p.pid}
              className="flex items-center justify-between gap-2 rounded-lg border border-[var(--warn)]/40 bg-[var(--warn)]/10 px-2.5 py-1.5 text-xs"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="tabular-nums text-[var(--text-muted)]">{p.pid}</span>
                  <span className="truncate font-medium">{p.name}</span>
                </div>
                <div className="truncate text-[var(--text-muted)]">{p.reason}</div>
              </div>
              <button
                type="button"
                disabled={!canKill || pendingPid === p.pid}
                onClick={() => handleKill(p.pid)}
                title={canKill ? 'Kill this process' : 'Only available from localhost'}
                className="flex shrink-0 items-center gap-1 rounded-md bg-[var(--bad)] px-2 py-1 font-medium text-white transition-opacity disabled:cursor-not-allowed disabled:opacity-50"
              >
                <Skull size={12} strokeWidth={2} />
                {pendingPid === p.pid ? 'Killing…' : 'Kill'}
              </button>
            </li>
          ))}
        </ul>
      )}

      {error && <p className="mt-2 text-xs text-[var(--bad)]">{error}</p>}
    </div>
  )
}
