import { Power } from 'lucide-react'
import { useState } from 'react'
import { controlService } from '../../lib/api'
import { formatBytes } from '../../lib/format'
import { COLOR } from '../../lib/theme'
import type { ServiceInfo } from '../../lib/types'
import { Card } from './Card'

/** The backend enforces this; checking here just avoids offering a button it would reject. */
const LOCAL_HOSTNAMES = new Set(['localhost', '127.0.0.1', '[::1]'])

export function ServiceCard({ service }: { service: ServiceInfo }) {
  const [pending, setPending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const canControl = LOCAL_HOSTNAMES.has(window.location.hostname)

  const toggle = () => {
    setPending(true)
    setError(null)
    controlService(service.running ? 'stop' : 'start')
      .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
      .finally(() => setPending(false))
  }

  return (
    <Card icon={Power} title={service.label} headline={service.running ? 'Running' : 'Stopped'}>
      <div className="text-xs text-[var(--text-muted)]">
        {service.running ? `RAM ${formatBytes(service.mem_bytes)}` : 'Not using any memory'}
      </div>
      <button
        type="button"
        disabled={!canControl || pending}
        onClick={toggle}
        className="cursor-pointer rounded-lg px-3 py-1.5 text-xs font-medium text-slate-950 disabled:cursor-not-allowed disabled:opacity-50"
        style={{ background: service.running ? COLOR.warn : COLOR.good }}
      >
        {pending ? '...' : service.running ? 'Stop' : 'Start'}
      </button>
      {!canControl && (
        <span className="text-[10px] text-[var(--text-muted)]">Only available from localhost</span>
      )}
      {error && (
        <span className="text-[10px]" style={{ color: COLOR.bad }}>
          {error}
        </span>
      )}
    </Card>
  )
}
