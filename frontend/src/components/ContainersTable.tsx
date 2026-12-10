import { Container } from 'lucide-react'
import { formatBytes, formatPct } from '../lib/format'
import type { ContainerInfo } from '../lib/types'

export function ContainersTable({ containers }: { containers: ContainerInfo[] }) {
  return (
    <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface)] p-4">
      <div className="mb-3 flex items-center gap-2 text-[var(--text-muted)]">
        <Container size={16} strokeWidth={2} />
        <span className="text-xs font-medium uppercase tracking-wide">
          Docker Containers ({containers.length})
        </span>
      </div>
      <div className="overflow-x-auto">
        <table className="w-full min-w-[320px] text-left text-sm">
          <thead>
            <tr className="text-xs text-[var(--text-muted)]">
              <th className="pb-2 font-medium">Name</th>
              <th className="pb-2 text-right font-medium">CPU</th>
              <th className="pb-2 text-right font-medium">RAM</th>
            </tr>
          </thead>
          <tbody>
            {containers.map((c) => (
              <tr key={c.name} className="border-t border-[var(--border)]">
                <td className="max-w-[260px] truncate py-1.5">{c.name}</td>
                <td className="py-1.5 text-right tabular-nums">{formatPct(c.cpu_pct, 1)}</td>
                <td className="py-1.5 text-right tabular-nums">{formatBytes(c.mem_bytes)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  )
}
