import { branchLabel } from '../../state/panel'
import { projectName, type Session } from '../../state/store'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'

export function BranchPicker({ session }: { session: Session }) {
  const store = useStore()
  const { branch, branches } = session.panel
  const here = `${session.info.branch ?? projectName(session.info.project)} · ${t.panel.thisSession}`
  const groups = [
    { label: t.panel.worktrees, list: branches.filter((one) => one.worktree) },
    { label: t.panel.kept, list: branches.filter((one) => !one.worktree) },
  ]
  if (branches.length === 0) {
    return (
      <p className="branch-row">
        <Icon name="branch" />
        <span className="branch-here">{here}</span>
      </p>
    )
  }
  return (
    <div className="branch-row">
      <Icon name="branch" />
      <span className="select">
        <select
          aria-label={t.panel.branch}
          value={branch ?? ''}
          onChange={(event) => void store.selectBranch(event.target.value || null)}
        >
          <option value="">{here}</option>
          {groups.map(
            ({ label, list }) =>
              list.length > 0 && (
                <optgroup key={label} label={label}>
                  {list.map((one) => (
                    <option key={one.name} value={one.name}>
                      {`${one.name} · ${branchLabel(session.conversation, one) ?? t.panel.otherAgent}`}
                    </option>
                  ))}
                </optgroup>
              ),
          )}
        </select>
        <Icon name="chevronDown" />
      </span>
    </div>
  )
}
