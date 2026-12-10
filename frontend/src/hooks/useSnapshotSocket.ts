import { useEffect, useRef, useState } from 'react'
import { fetchSnapshot, wsUrl } from '../lib/api'
import type { Snapshot } from '../lib/types'

const MAX_BUFFER = 120
const MAX_BACKOFF_MS = 10_000

export interface SnapshotSocketState {
  snapshot: Snapshot | null
  history: Snapshot[]
  connected: boolean
}

export function useSnapshotSocket(): SnapshotSocketState {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [history, setHistory] = useState<Snapshot[]>([])
  const [connected, setConnected] = useState(false)

  const bufferRef = useRef<Snapshot[]>([])

  useEffect(() => {
    let cancelled = false
    let socket: WebSocket | null = null
    let reconnectTimer: ReturnType<typeof setTimeout> | null = null
    let backoffMs = 500

    fetchSnapshot()
      .then((snap) => {
        if (!cancelled) setSnapshot(snap)
      })
      .catch(() => {
        /* WS connection below will populate this shortly */
      })

    function connect() {
      socket = new WebSocket(wsUrl('/ws'))

      socket.onopen = () => {
        backoffMs = 500
        setConnected(true)
      }

      socket.onmessage = (event) => {
        try {
          const snap: Snapshot = JSON.parse(event.data)
          setSnapshot(snap)
          const next = [...bufferRef.current, snap].slice(-MAX_BUFFER)
          bufferRef.current = next
          setHistory(next)
        } catch {
          /* ignore malformed frame */
        }
      }

      const scheduleReconnect = () => {
        setConnected(false)
        if (cancelled || document.hidden) return
        reconnectTimer = setTimeout(connect, backoffMs)
        backoffMs = Math.min(backoffMs * 2, MAX_BACKOFF_MS)
      }

      socket.onclose = scheduleReconnect
      socket.onerror = () => socket?.close()
    }

    // A hidden tab draws nothing, so disconnect and let the server idle.
    function onVisibilityChange() {
      if (reconnectTimer) clearTimeout(reconnectTimer)
      if (socket) {
        socket.onclose = socket.onerror = socket.onmessage = null
        socket.close()
        socket = null
      }
      setConnected(false)
      if (!document.hidden) connect()
    }
    document.addEventListener('visibilitychange', onVisibilityChange)

    if (!document.hidden) connect()

    return () => {
      cancelled = true
      document.removeEventListener('visibilitychange', onVisibilityChange)
      if (reconnectTimer) clearTimeout(reconnectTimer)
      socket?.close()
    }
  }, [])

  return { snapshot, history, connected }
}
