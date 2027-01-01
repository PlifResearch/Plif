import { useState } from 'react'
import type { Conversation } from '../../state/conversation'
import { formatCompact, formatNumber } from '../../state/format'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'

export function Monitors({ conversation }: { conversation: Conversation }) {
  const store = useStore()
  return (
    <p className="monitors">
      <Icon name="monitor" />
      {t.status.monitors(conversation.monitors)}
      {!conversation.running && (
        <button type="button" className="text-button" onClick={() => void store.stopMonitors()}>
          {t.status.stopMonitors}
        </button>
      )}
    </p>
  )
}

export function UsageMeter({ conversation }: { conversation: Conversation }) {
  const [open, setOpen] = useState(false)
  const { total, contextTokens } = conversation
  const sum = total.input_tokens + total.output_tokens
  if (sum === 0) return null
  const rows = [
    [t.status.context, contextTokens],
    [t.status.input, total.input_tokens],
    [t.status.cached, total.cached_input_tokens],
    [t.status.output, total.output_tokens],
    [t.status.reasoning, total.reasoning_tokens],
    [t.status.total, sum],
  ] as const
  return (
    <div className="menu-root usage-root" onKeyDown={(e) => e.key === 'Escape' && open && (e.stopPropagation(), setOpen(false))}>
      <button
        type="button"
        className="chip numbers quiet"
        aria-expanded={open}
        aria-label={`${t.status.usage}: ${formatNumber(sum)}`}
        onClick={() => setOpen(!open)}
        onBlur={() => setOpen(false)}
      >
        {t.status.tokens(formatCompact(sum))}
      </button>
      {open && (
        <dl className="popover usage end">
          {rows.map(([name, value]) => (
            <div key={name}>
              <dt>{name}</dt>
              <dd>{formatNumber(value)}</dd>
            </div>
          ))}
        </dl>
      )}
    </div>
  )
}
