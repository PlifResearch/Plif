import { useState } from 'react'
import { age } from '../../state/format'
import type { ChatEntry } from '../../state/projects'
import { sessionMark } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon, type IconName } from '../icons/Icon'

const marks: Record<'running' | 'needs' | 'failed', IconName> = { running: 'running', needs: 'lock', failed: 'alert' }

export function ChatRow({ project, chat }: { project: string; chat: ChatEntry }) {
  const store = useStore()
  const { sessions, activeId, view } = useAppState()
  const [mode, setMode] = useState<'rest' | 'rename' | 'remove'>('rest')
  const [name, setName] = useState(chat.title)
  const session = sessions.find((s) => s.info.id === chat.session)
  const mark = session ? sessionMark(session) : 'idle'
  const current = view === 'chat' && chat.session !== null && chat.session === activeId
  const title = chat.title || t.sidebar.untitled
  const [value, unit] = age(chat.updated_ms, Date.now())

  if (mode === 'rename') {
    return (
      <li>
        <form
          onSubmit={(event) => {
            event.preventDefault()
            setMode('rest')
            void store.renameChat(project, chat.id, name)
          }}
        >
          <input
            className="side-input"
            aria-label={t.sidebar.renameLabel}
            autoFocus
            value={name}
            onFocus={(event) => event.currentTarget.select()}
            onChange={(event) => setName(event.target.value)}
            onBlur={() => setMode('rest')}
            onKeyDown={(event) => {
              if (event.key !== 'Escape') return
              event.stopPropagation()
              setMode('rest')
            }}
          />
        </form>
      </li>
    )
  }

  if (mode === 'remove') {
    return (
      <li className="side-confirm">
        <span>{t.sidebar.confirmRemove}</span>
        <button type="button" className="text-button danger" onClick={() => void store.deleteChat(project, chat.id)}>
          {t.sidebar.confirm}
        </button>
        <button type="button" className="text-button" autoFocus onClick={() => setMode('rest')}>
          {t.cancel}
        </button>
      </li>
    )
  }

  return (
    <li className="side-item">
      <button
        type="button"
        className="side-row chat-row"
        aria-current={current}
        onClick={() => void store.openChat(project, chat.id)}
      >
        <span className="side-name">{title}</span>
        {mark === 'idle' ? (
          <span className="side-age">{t.sidebar.age[unit](value)}</span>
        ) : (
          <span className={`mark mark-${mark}`}>
            <Icon name={marks[mark]} spin={mark === 'running'} />
            <span className={mark === 'running' ? 'visually-hidden' : undefined}>{t.sidebar.state[mark]}</span>
          </span>
        )}
      </button>
      <span className="side-tools">
        <button
          type="button"
          className="icon-button small"
          aria-label={t.sidebar.rename(title)}
          onClick={() => {
            setName(chat.title)
            setMode('rename')
          }}
        >
          <Icon name="rename" />
        </button>
        <button type="button" className="icon-button small" aria-label={t.sidebar.remove(title)} onClick={() => setMode('remove')}>
          <Icon name="trash" />
        </button>
      </span>
    </li>
  )
}
