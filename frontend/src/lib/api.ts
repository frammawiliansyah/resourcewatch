import type { FanMode, FanReport, Snapshot } from './types'

export async function fetchSnapshot(): Promise<Snapshot> {
  const res = await fetch('/api/snapshot')
  if (!res.ok) throw new Error(`GET /api/snapshot failed: ${res.status}`)
  return res.json()
}

export async function fetchFans(): Promise<FanReport> {
  const res = await fetch('/api/fans')
  if (!res.ok) throw new Error(`GET /api/fans failed: ${res.status}`)
  return res.json()
}

export async function setFanMode(mode: FanMode): Promise<FanReport> {
  const res = await fetch('/api/fans/mode', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ mode }),
  })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw new Error(body.error ?? `POST /api/fans/mode failed: ${res.status}`)
  }
  return res.json()
}

export async function killProcess(pid: number): Promise<void> {
  const res = await fetch('/api/processes/kill', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ pid }),
  })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw new Error(body.error ?? `POST /api/processes/kill failed: ${res.status}`)
  }
}

export async function controlService(action: 'start' | 'stop'): Promise<void> {
  const res = await fetch('/api/service', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ action }),
  })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw new Error(body.error ?? `POST /api/service failed: ${res.status}`)
  }
}

export async function controlGameMode(action: 'on' | 'off'): Promise<void> {
  const res = await fetch('/api/gamemode', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ action }),
  })
  if (!res.ok) {
    const body = await res.json().catch(() => ({}))
    throw new Error(body.error ?? `POST /api/gamemode failed: ${res.status}`)
  }
}

export function wsUrl(path: string): string {
  const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${protocol}//${window.location.host}${path}`
}
