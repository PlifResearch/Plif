import { useState } from 'react'
import type { FileChange } from '../../bridge/contract'
import { baseName } from '../../state/format'
import type { Session } from '../../state/store'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { DiffCounts, DiffView } from '../tools/DiffView'

function FileEntry({ change }: { change: FileChange }) {
  const [open, setOpen] = useState(false)
  const name = baseName(change.path)
  return (
    <li>
      <button type="button" className="file-row" aria-expanded={open} title={change.path} onClick={() => setOpen(!open)}>
        <Icon name="file" />
        <span className="file-name">
          <span>{name}</span>
          <span className="quiet">
            {change.old === null ? t.diff.created : t.diff.modified}
            {change.path === name ? '' : `  ${change.path.slice(0, -name.length - 1)}`}
          </span>
        </span>
        <DiffCounts change={change} />
      </button>
      {open && <DiffView change={change} />}
    </li>
  )
}

export function ChangesPanel({ session }: { session: Session }) {
  const changes = Object.values(session.conversation.changes)
  return (
    <aside className="panel" aria-label={t.panel.title}>
      <header>
        <h2>{t.panel.title}</h2>
        {changes.length > 0 && <span className="quiet numbers">{t.panel.count(changes.length)}</span>}
      </header>
      {changes.length === 0 ? (
        <p className="quiet">{t.panel.empty}</p>
      ) : (
        <ul>
          {changes.map((change) => (
            <FileEntry key={change.path} change={change} />
          ))}
        </ul>
      )}
    </aside>
  )
}
