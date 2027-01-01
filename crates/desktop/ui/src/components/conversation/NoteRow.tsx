import type { Item, Note } from '../../state/conversation'
import { formatCompact } from '../../state/format'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'

function words(note: Note): string {
  switch (note.type) {
    case 'text':
      return note.text
    case 'interrupted':
      return t.conversation.interrupted
    case 'failed':
      return `${t.conversation.failed} ${note.message}`
    case 'compacted':
      return t.conversation.compacted(formatCompact(note.tokens))
    case 'context_cleared':
      return t.conversation.contextCleared
    case 'model_changed':
      return t.conversation.modelChanged(note.model)
  }
}

export function NoteRow({ item }: { item: Extract<Item, { kind: 'note' }> }) {
  return (
    <p className={`note note-${item.tone}`} role={item.tone === 'error' ? 'alert' : undefined}>
      {item.tone !== 'info' && <Icon name="alert" />}
      <span>{words(item.note)}</span>
    </p>
  )
}
