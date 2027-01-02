import { memo, useEffect } from 'react'
import type { FileChange } from '../../bridge/contract'
import { baseName } from '../../state/format'
import { branchesKey, type BranchDiff } from '../../state/panel'
import type { Session } from '../../state/store'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'
import { DiffCounts, DiffView } from '../tools/DiffView'
import { BranchPicker } from './BranchPicker'

const FileRow = memo(function FileRow({ change, current }: { change: FileChange; current: boolean }) {
  const store = useStore()
  const name = baseName(change.path)
  return (
    <li>
      <button
        type="button"
        className="file-row"
        aria-current={current}
        title={change.path}
        onClick={() => store.selectFile(change.path)}
      >
        <Icon name="file" />
        <span className="file-path">
          <span className="file-folder">{change.path.slice(0, -name.length)}</span>
          <span className="file-name">{name}</span>
        </span>
        <DiffCounts change={change} />
      </button>
    </li>
  )
})

function BranchNote({ diff }: { diff: BranchDiff }) {
  const store = useStore()
  if (diff.status === 'loading') return <p className="pane-note late">{t.panel.reading}</p>
  if (diff.status === 'ready') return <p className="pane-note">{t.panel.emptyBranch}</p>
  return (
    <div className="pane-note" role="alert">
      <p>{diff.message}</p>
      <button type="button" className="text-button" onClick={() => void store.refreshBranches()}>
        {t.retry}
      </button>
    </div>
  )
}

export function ChangesPanel({ session }: { session: Session }) {
  const store = useStore()
  const { conversation, panel } = session
  const { open, branch, branchDiff, file } = panel
  const key = branchesKey(conversation, branch)
  const ofBranch = branchDiff.status === 'ready' ? branchDiff.changes : []
  const changes = branch === null ? Object.values(conversation.changes) : ofBranch
  const current = changes.find((change) => change.path === file) ?? changes[0]

  useEffect(() => {
    if (open) void store.refreshBranches()
  }, [open, key])

  return (
    <>
      <header className="pane-head">
        <h2>{t.panel.names.diff}</h2>
        <span className="quiet">{t.panel.readOnly}</span>
        <span className="spacer" />
        <button
          type="button"
          className="button small"
          disabled={!current}
          onClick={() => current && store.openInEditor(current.path)}
        >
          <Icon name="code" />
          {t.panel.openInEditor}
        </button>
      </header>
      <BranchPicker session={session} />
      {current ? (
        <>
          <ul className="file-list" aria-label={t.panel.files}>
            {changes.map((change) => (
              <FileRow key={change.path} change={change} current={change === current} />
            ))}
          </ul>
          <DiffView key={`${branch} ${current.path}`} change={current} />
        </>
      ) : branch === null ? (
        <p className="pane-note">{t.panel.empty}</p>
      ) : (
        <BranchNote diff={branchDiff} />
      )}
    </>
  )
}
