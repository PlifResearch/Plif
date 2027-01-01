import { useEffect, useRef } from 'react'
import type { WorkflowAgent } from '../../bridge/contract'
import { formatNumber } from '../../state/format'
import { duration, live } from '../../state/workflow'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { StatusMark } from './status'

export function AgentDetail({ agent, onClose, onStop }: { agent: WorkflowAgent; onClose: () => void; onStop: () => void }) {
  const root = useRef<HTMLElement>(null)
  useEffect(() => root.current?.focus(), [agent.id])
  const facts = [
    [t.workflow.tools, formatNumber(agent.tool_calls)],
    [t.workflow.input, formatNumber(agent.input_tokens)],
    [t.workflow.output, formatNumber(agent.output_tokens)],
    [t.workflow.files, formatNumber(agent.changed_files)],
    [t.workflow.time, duration(agent.elapsed_ms)],
  ]
  return (
    <aside ref={root} className="agent-detail" tabIndex={-1} aria-label={t.workflow.detail}>
      <header>
        <h3>{agent.label}</h3>
        <button type="button" className="icon-button small" aria-label={t.workflow.closeDetail} onClick={onClose}>
          <Icon name="close" />
        </button>
      </header>
      <StatusMark status={agent.status} named />
      <h4>{t.workflow.task}</h4>
      <p>{agent.task}</p>
      {agent.activity && live.includes(agent.status) && (
        <>
          <h4>{t.workflow.activity}</h4>
          <p>{agent.activity}</p>
        </>
      )}
      <h4>{t.workflow.result}</h4>
      <p className={agent.summary ? undefined : 'quiet'}>{agent.summary ?? t.workflow.pending}</p>
      <h4>{t.workflow.branch}</h4>
      <p className={agent.branch ? 'mono' : 'quiet'}>{agent.branch ?? t.workflow.noBranch}</p>
      <dl className="agent-facts numbers">
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {live.includes(agent.status) && (
        <button type="button" className="button" onClick={onStop}>
          <Icon name="stop" />
          {t.workflow.stopAgent}
        </button>
      )}
    </aside>
  )
}
