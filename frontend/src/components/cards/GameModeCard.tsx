import { Gamepad2 } from 'lucide-react'
import { useState } from 'react'
import { controlGameMode } from '../../lib/api'
import { COLOR } from '../../lib/theme'
import type { GameModeInfo } from '../../lib/types'
import { Card } from './Card'

/** The backend enforces this; checking here just avoids offering a button it would reject. */
const LOCAL_HOSTNAMES = new Set(['localhost', '127.0.0.1', '[::1]'])

export function GameModeCard({ gamemode }: { gamemode: GameModeInfo }) {
  const [requested, setRequested] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const canControl = LOCAL_HOSTNAMES.has(window.location.hostname)
  // The backend reports "busy" a moment after the request, so bridge the gap.
  const busy = gamemode.busy || requested

  const toggle = () => {
    setRequested(true)
    setError(null)
    controlGameMode(gamemode.on ? 'off' : 'on')
      .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
      .finally(() => setTimeout(() => setRequested(false), 1500))
  }

  const headline = busy ? (gamemode.on ? 'Restoring...' : 'Starting...') : gamemode.on ? 'On' : 'Off'
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`
  const text = gamemode.on
    ? `${plural(gamemode.stopped, 'container')} and ${plural(gamemode.services, 'service')} stopped, fans at 100%. Turn off brings them back and sets the fans to Auto.`
    : 'Stops background containers, databases and the OpenClaw gateway, and sets the fans to 100%. Turn off restores everything and sets the fans back to Auto.'

  return (
    <Card icon={Gamepad2} title="Game Mode" headline={headline}>
      <div className="text-xs text-[var(--text-muted)]">{text}</div>
      <button
        type="button"
        role="switch"
        aria-checked={gamemode.on}
        disabled={!canControl || busy}
        onClick={toggle}
        className="cursor-pointer self-start rounded-lg px-3 py-1.5 text-xs font-medium text-slate-950 disabled:cursor-not-allowed disabled:opacity-50"
        style={{ background: gamemode.on ? COLOR.warn : COLOR.good }}
      >
        {busy ? '...' : gamemode.on ? 'Turn off' : 'Turn on'}
      </button>
      {!canControl && (
        <span className="text-[10px] text-[var(--text-muted)]">Only available from localhost</span>
      )}
      {(error ?? gamemode.error) && (
        <span className="text-[10px]" style={{ color: COLOR.bad }}>
          {error ?? gamemode.error}
        </span>
      )}
    </Card>
  )
}
