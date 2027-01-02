import { memo, useMemo, useState } from 'react'
import type { FileChange } from '../../bridge/contract'
import { diffChange } from '../../state/diff'
import { t } from '../../strings'

const limit = 200

// A no-break space holds the indent on the same line as the code when it wraps.
const holdIndent = (text: string) => text.replace(/^ +/, (indent) => '\u00a0'.repeat(indent.length))

export const DiffView = memo(function DiffView({ change }: { change: FileChange }) {
  const diff = useMemo(() => diffChange(change), [change])
  const [all, setAll] = useState(false)
  const lines = all ? diff.lines : diff.lines.slice(0, limit)
  if (diff.lines.length === 0) return <p className="quiet">{t.diff.same}</p>
  return (
    <div className="diff">
      <div className="diff-scroll" tabIndex={0} role="region" aria-label={change.path}>
        <table>
          <tbody>
            {lines.map((line, index) => (
              <tr key={index} className={`diff-${line.kind}`}>
                <td className="diff-number">{line.newLine ?? ''}</td>
                <td className="diff-sign">{line.kind === 'add' ? '+' : line.kind === 'remove' ? '−' : ''}</td>
                <td className="diff-text">{holdIndent(line.text)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {!all && diff.lines.length > limit && (
        <button type="button" className="text-button" onClick={() => setAll(true)}>
          {t.tools.showAll(diff.lines.length)}
        </button>
      )}
    </div>
  )
})

export function DiffCounts({ change }: { change: FileChange }) {
  const diff = useMemo(() => diffChange(change), [change])
  return (
    <span className="counts">
      {diff.added > 0 && <span className="counts-add">{t.diff.added(diff.added)}</span>}
      {diff.removed > 0 && <span className="counts-remove">{t.diff.removed(diff.removed)}</span>}
    </span>
  )
}
