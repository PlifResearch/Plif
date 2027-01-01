import type { Session } from '../../state/store'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { ToolGroup } from '../tools/ToolGroup'
import { WorkflowCard } from '../workflows/WorkflowCard'
import { Markdown } from './Markdown'
import { NoteRow } from './NoteRow'
import { TurnStatus } from './TurnStatus'
import { useFollow } from './useFollow'
import { UserMessage } from './UserMessage'

export function Conversation({ session }: { session: Session }) {
  const { items, running } = session.conversation
  const users = items.filter((item) => item.kind === 'user').length
  const follow = useFollow(session.info.id, users)
  return (
    <div className="conversation-frame">
      <div
        className="conversation"
        ref={follow.scroller}
        onScroll={follow.onScroll}
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label={t.conversation.label}
      >
        <div className="measure" ref={follow.content}>
          {items.length === 0 && (
            <div className="empty">
              <p>{t.conversation.empty}</p>
              <p className="quiet">{t.conversation.emptyHint}</p>
            </div>
          )}
          {items.map((item, index) => {
            switch (item.kind) {
              case 'user':
                return <UserMessage key={item.id} item={item} />
              case 'assistant':
                return (
                  <article key={item.id} aria-label={t.conversation.plif} aria-busy={item.streaming}>
                    <Markdown source={item.text} streaming={item.streaming} />
                  </article>
                )
              case 'tools':
                return <ToolGroup key={item.id} tools={item.tools} finished={!running || index < items.length - 1} />
              case 'note':
                return <NoteRow key={item.id} item={item} />
              case 'workflow': {
                const workflow = session.conversation.workflows[item.workflowId]
                return workflow && <WorkflowCard key={item.id} workflow={workflow} />
              }
            }
          })}
          <TurnStatus conversation={session.conversation} />
        </div>
      </div>
      {follow.away && (
        <button type="button" className="to-end" onClick={follow.toEnd}>
          <Icon name="down" />
          {t.conversation.toEnd}
        </button>
      )}
    </div>
  )
}
