import { ArrowDown, ArrowUp, HardDrive, Network } from 'lucide-react'
import type { LucideIcon } from 'lucide-react'
import { formatRate } from '../../lib/format'
import { COLOR } from '../../lib/theme'
import type { Snapshot } from '../../lib/types'
import { Sparkline } from '../charts/Sparkline'
import { Card } from './Card'

function Rate({
  down,
  value,
  data,
  label,
}: {
  down: boolean
  value: number
  data: number[]
  label: string
}) {
  const Arrow = down ? ArrowDown : ArrowUp
  const color = down ? COLOR.good : COLOR.accent
  return (
    <div className="min-w-0">
      <div className="mb-1 flex items-center gap-1.5 text-sm">
        <Arrow size={13} style={{ color }} />
        <span className="font-medium tabular-nums">{formatRate(value)}</span>
        <span className="text-xs text-[var(--text-muted)]">{label}</span>
      </div>
      <Sparkline data={data} color={color} height={28} />
    </div>
  )
}

function Section({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children: React.ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center gap-1.5 text-xs text-[var(--text-muted)]">
        <Icon size={13} />
        <span>{title}</span>
      </div>
      <div className="grid grid-cols-2 gap-3">{children}</div>
    </div>
  )
}

/** Network and disk throughput in one card: each is a download/upload or read/write pair. */
export function NetworkDiskCard({ snapshot, history }: { snapshot: Snapshot; history: Snapshot[] }) {
  const { network, disk_io } = snapshot

  return (
    <Card icon={Network} title="Network & Disk I/O">
      <div className="flex flex-col gap-4">
        <Section icon={Network} title="Network">
          <Rate down value={network.rx_bytes_per_sec} data={history.map((s) => s.network.rx_bytes_per_sec)} label="down" />
          <Rate down={false} value={network.tx_bytes_per_sec} data={history.map((s) => s.network.tx_bytes_per_sec)} label="up" />
        </Section>
        <div className="border-t border-[var(--border)]" />
        <Section icon={HardDrive} title="Disk I/O">
          <Rate down value={disk_io.read_bytes_per_sec} data={history.map((s) => s.disk_io.read_bytes_per_sec)} label="read" />
          <Rate down={false} value={disk_io.write_bytes_per_sec} data={history.map((s) => s.disk_io.write_bytes_per_sec)} label="write" />
        </Section>
      </div>
    </Card>
  )
}
