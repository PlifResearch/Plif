import { useLayoutEffect, useRef, type RefObject } from 'react'
import type { WorkflowAgent } from '../../bridge/contract'
import { formatCompact } from '../../state/format'
import { duration } from '../../state/workflow'
import { t } from '../../strings'
import { reducedMotion } from '../icons/motion'
import { StatusMark } from './status'

const born = 560
const gap = 70

export function AgentCard({
  agent,
  order,
  source,
  selected,
  onSelect,
}: {
  agent: WorkflowAgent
  order: number
  source: RefObject<HTMLElement | null>
  selected: boolean
  onSelect: () => void
}) {
  const card = useRef<HTMLButtonElement>(null)

  useLayoutEffect(() => {
    const element = card.current
    const origin = source.current?.getBoundingClientRect()
    if (!element || !origin || reducedMotion()) return
    const box = element.getBoundingClientRect()
    const x = origin.x + origin.width / 2 - (box.x + box.width / 2)
    const y = origin.y + origin.height / 2 - (box.y + box.height / 2)
    const timing = { duration: born, delay: Math.min(order * gap, 640), fill: 'backwards' as const }
    const travel = element.animate(
      [
        { transform: `translate(${x}px, ${y}px) scale(0.12)`, opacity: 0, borderRadius: '50%' },
        { opacity: 1, offset: 0.3 },
        { transform: 'none', opacity: 1 },
      ],
      { ...timing, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' },
    )
    element.classList.add('is-born')
    element.style.setProperty('--born-delay', `${timing.delay + born * 0.55}ms`)
    return () => travel.cancel()
  }, [])

  return (
    <button
      ref={card}
      type="button"
      className={`agent-card is-${agent.status}`}
      aria-pressed={selected}
      onClick={onSelect}
    >
      <span className="agent-head">
        <StatusMark status={agent.status} />
        <span className="agent-name">{agent.label}</span>
        <span className="agent-time numbers">{duration(agent.elapsed_ms)}</span>
      </span>
      <span className="agent-task">{agent.task}</span>
      <span className="agent-now">
        {agent.status === 'completed' || agent.status === 'failed'
          ? (agent.summary ?? t.workflow.status[agent.status])
          : (agent.activity ?? t.workflow.status[agent.status])}
      </span>
      <span className="agent-foot numbers">
        <span>{t.workflow.toolCount(agent.tool_calls)}</span>
        <span>{t.workflow.tokens(formatCompact(agent.input_tokens + agent.output_tokens))}</span>
        {agent.branch && <span className="agent-branch">{agent.branch}</span>}
      </span>
    </button>
  )
}
