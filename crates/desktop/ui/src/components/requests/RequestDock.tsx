import { useEffect, useRef } from 'react'
import type { Session } from '../../state/store'
import { focusComposerIfLost } from '../common/focus'
import { ApprovalCard } from './ApprovalCard'
import { PlanCard } from './PlanCard'
import { QuestionsCard } from './QuestionsCard'

export function RequestDock({ session }: { session: Session }) {
  const approval = session.conversation.approvals[0]
  const interaction = session.conversation.interactions[0]
  const pending = Boolean(approval ?? interaction)
  const wasPending = useRef(pending)
  useEffect(() => {
    if (wasPending.current && !pending) focusComposerIfLost()
    wasPending.current = pending
  }, [pending])
  if (approval) return <ApprovalCard key={approval.id} approval={approval} />
  if (!interaction) return null
  return interaction.request.type === 'questions' ? (
    <QuestionsCard key={interaction.id} id={interaction.id} questions={interaction.request.questions} />
  ) : (
    <PlanCard key={interaction.id} id={interaction.id} path={interaction.request.path} markdown={interaction.request.markdown} />
  )
}
