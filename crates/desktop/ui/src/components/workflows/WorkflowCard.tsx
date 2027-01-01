import type { WorkflowState } from '../../bridge/contract'
import { formatCompact } from '../../state/format'
import { duration, tally, tokensOf } from '../../state/workflow'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'
import { StatusMark } from './status'

export function WorkflowCard({ workflow }: { workflow: WorkflowState }) {
  const store = useStore()
  const failed = tally(workflow.agents, 'failed')
  const waiting = tally(workflow.agents, 'waiting')
  return (
    <section className="flow-card" aria-label={workflow.name}>
      <header>
        <StatusMark status={workflow.status} />
        <h3>{workflow.name}</h3>
        <button type="button" className="button" onClick={() => store.openWorkflow(workflow.id)}>
          <Icon name="widget" />
          {t.workflow.open}
        </button>
      </header>
      <ul className="flow-cells" aria-hidden="true">
        {workflow.agents.map((agent) => (
          <li key={agent.id} className={`is-${agent.status}`} title={agent.label} />
        ))}
      </ul>
      <p className="quiet numbers">
        {[
          t.workflow.agents(workflow.agents.length),
          tally(workflow.agents, 'running') > 0 && t.workflow.active(tally(workflow.agents, 'running')),
          waiting > 0 && t.workflow.waiting(waiting),
          failed > 0 && t.workflow.failed(failed),
          t.workflow.tokens(formatCompact(tokensOf(workflow.agents))),
          duration(workflow.elapsed_ms),
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
    </section>
  )
}
