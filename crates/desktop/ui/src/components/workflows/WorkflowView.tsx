import { useRef, useState } from 'react'
import type { WorkflowState } from '../../bridge/contract'
import { Orb } from '../../effects/Orb'
import { formatCompact } from '../../state/format'
import { byPhase, density, duration, tally, tokensOf } from '../../state/workflow'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'
import { AgentCard } from './AgentCard'
import { AgentDetail } from './AgentDetail'
import { StatusMark } from './status'

export function WorkflowView({ workflow }: { workflow: WorkflowState }) {
  const store = useStore()
  const source = useRef<HTMLSpanElement>(null)
  const [selected, setSelected] = useState<string | null>(null)
  const chosen = workflow.agents.find((agent) => agent.id === selected)
  const running = workflow.status === 'running'
  const active = tally(workflow.agents, 'running')
  const waiting = tally(workflow.agents, 'waiting')
  const failed = tally(workflow.agents, 'failed')
  let order = 0

  return (
    <div className="flow" data-density={density(workflow.agents.length)}>
      <header className="flow-head">
        <button type="button" className="icon-button flow-back" aria-label={t.workflow.close} title={t.workflow.close} onClick={() => store.openWorkflow(null)}>
          <Icon name="chevronRight" />
        </button>
        <div>
          <h2>{workflow.name}</h2>
          <p className="quiet">{workflow.goal}</p>
        </div>
        {running && (
          <button type="button" className="button" onClick={() => void store.stopWorkflow(workflow.id, null)}>
            <Icon name="stop" />
            {t.workflow.stopAll}
          </button>
        )}
      </header>
      <p className="flow-totals numbers" role="status">
        <StatusMark status={workflow.status} named />
        <span>{t.workflow.agents(workflow.agents.length)}</span>
        {active > 0 && <span>{t.workflow.active(active)}</span>}
        {waiting > 0 && <span className="is-waiting">{t.workflow.waiting(waiting)}</span>}
        {failed > 0 && <span className="is-failed">{t.workflow.failed(failed)}</span>}
        <span>{t.workflow.tokens(formatCompact(tokensOf(workflow.agents)))}</span>
        <span>{duration(workflow.elapsed_ms)}</span>
      </p>
      <div className="flow-body">
        <div className="flow-scroll" tabIndex={0}>
          <div className="flow-lead">
            <span ref={source} className="flow-source">
              <Orb size={44} busy={running} />
            </span>
            <div>
              <strong>{t.workflow.orchestrator}</strong>
              <p aria-live="polite">{workflow.note}</p>
            </div>
          </div>
          <ol className="flow-phases">
            {byPhase(workflow).map((phase) => (
              <li key={phase.index} className={`is-${phase.status}`}>
                <h3>
                  {phase.title}
                  <span className="quiet numbers">{phase.agents.length > 0 && t.workflow.agents(phase.agents.length)}</span>
                </h3>
                <div className="flow-grid">
                  {phase.agents.map((agent) => (
                    <AgentCard
                      key={agent.id}
                      agent={agent}
                      order={order++}
                      source={source}
                      selected={agent.id === selected}
                      onSelect={() => setSelected(agent.id === selected ? null : agent.id)}
                    />
                  ))}
                </div>
              </li>
            ))}
          </ol>
        </div>
        {chosen && (
          <AgentDetail
            agent={chosen}
            onClose={() => setSelected(null)}
            onStop={() => void store.stopWorkflow(workflow.id, chosen.id)}
          />
        )}
      </div>
    </div>
  )
}
