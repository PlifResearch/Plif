import { useRef } from 'react'
import type { Approval } from '../../state/conversation'
import { formatArguments, parseArguments } from '../../state/tools'
import { t } from '../../strings'
import { useClaimFocus } from '../common/focus'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'

export function ApprovalCard({ approval }: { approval: Approval }) {
  const store = useStore()
  const root = useRef<HTMLElement>(null)
  const command = parseArguments(approval.args)['command']

  useClaimFocus(root, approval.id)

  const { sessions, activeId } = useAppState()
  const workflows = sessions.find((s) => s.info.id === activeId)?.conversation.workflows ?? {}
  const agentName =
    Object.values(workflows)
      .flatMap((w) => w.agents)
      .find((a) => a.id === approval.agent)?.label ?? approval.agent ?? ''

  return (
    <section
      ref={root}
      className="request approval"
      tabIndex={-1}
      aria-label={t.approval.title}
      onKeyDown={(event) => {
        const key = event.key.toLowerCase()
        if (event.ctrlKey || event.metaKey || event.altKey || !['y', 'n', 'escape'].includes(key)) return
        event.preventDefault()
        event.stopPropagation()
        void store.answerApproval(approval.id, key === 'y')
      }}
    >
      <h2>
        <Icon name="lock" />
        {t.approval.title}
      </h2>
      <p className="approval-what">
        <strong>{t.tools.verbs[approval.name] ?? approval.name}</strong>
      </p>
      {approval.reason && <p>{approval.reason}</p>}
      {approval.agent && <p className="quiet">{t.approval.fromAgent(agentName)}</p>}
      <pre className="output" tabIndex={0}>
        {approval.name === 'bash' && typeof command === 'string' ? command : formatArguments(approval.args)}
      </pre>
      <div className="request-actions">
        <button type="button" className="button primary" onClick={() => void store.answerApproval(approval.id, true)}>
          {t.approval.allow}
        </button>
        <button type="button" className="button" onClick={() => void store.answerApproval(approval.id, false)}>
          {t.approval.deny}
        </button>
        <span className="quiet">{t.approval.hint}</span>
      </div>
    </section>
  )
}
