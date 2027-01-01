import { useEffect, useState } from 'react'
import { Orb } from '../../effects/Orb'
import { formatCompact } from '../../state/format'
import type { Session } from '../../state/store'
import { duration, tokensOf } from '../../state/workflow'
import { t } from '../../strings'
import { useStore } from '../context'
import { StatusMark } from '../workflows/status'

function Elapsed({ running }: { running: boolean }) {
  const [time, setTime] = useState(0)
  useEffect(() => {
    if (!running) return
    const started = Date.now()
    setTime(0)
    const timer = setInterval(() => setTime(Date.now() - started), 1000)
    return () => clearInterval(timer)
  }, [running])
  return <>{duration(time)}</>
}

export function Observatory({ session }: { session: Session }) {
  const store = useStore()
  const { conversation } = session
  const workflows = Object.values(conversation.workflows)
  const agents = workflows.flatMap((w) => w.agents)
  const needs = conversation.approvals.length + conversation.interactions.length > 0
  const tools = conversation.items.reduce((n, item) => n + (item.kind === 'tools' ? item.tools.length : 0), 0)
  const total = conversation.total.input_tokens + conversation.total.output_tokens + tokensOf(agents)
  const state = needs ? t.observatory.needs : conversation.running ? t.observatory.working : t.observatory.resting
  const facts = [
    [t.observatory.tokens, formatCompact(total)],
    [t.observatory.tools, String(tools)],
    [t.observatory.files, String(Object.keys(conversation.changes).length)],
  ]
  return (
    <aside className="observatory" aria-label={t.observatory.title}>
      <div className="observatory-core">
        <Orb size={120} busy={conversation.running && !needs} />
        <strong>{state}</strong>
        <span className="quiet numbers">
          {t.observatory.elapsed}: <Elapsed running={conversation.running} />
        </span>
      </div>
      <dl className="observatory-facts numbers">
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      <h2>{t.observatory.agents}</h2>
      {agents.length === 0 ? (
        <p className="quiet">{t.observatory.noAgents}</p>
      ) : (
        workflows.map((workflow) => (
          <button key={workflow.id} type="button" className="observatory-flow" onClick={() => store.openWorkflow(workflow.id)}>
            <span>{workflow.name}</span>
            <ul>
              {workflow.agents.slice(0, 8).map((agent) => (
                <li key={agent.id}>
                  <StatusMark status={agent.status} />
                  <span>{agent.label}</span>
                </li>
              ))}
            </ul>
            {workflow.agents.length > 8 && <span className="quiet">{t.workflow.agents(workflow.agents.length)}</span>}
          </button>
        ))
      )}
    </aside>
  )
}
