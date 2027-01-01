import { memo, useState } from 'react'
import type { Tool } from '../../state/conversation'
import { toolTarget } from '../../state/tools'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { DiffCounts } from './DiffView'
import { safeImage } from './images'
import { toolIcon } from './status'
import { ToolDetail } from './ToolDetail'

export const ToolRow = memo(function ToolRow({ tool }: { tool: Tool }) {
  const [open, setOpen] = useState(false)
  const preview = tool.content.flatMap((c) => (c.type === 'image' ? [safeImage(c)] : [])).find(Boolean)
  return (
    <li className={`tool tool-${tool.status}`}>
      <button type="button" className="tool-row" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon name={toolIcon(tool)} spin={tool.status === 'running'} />
        <span className="tool-verb">{t.tools.verbs[tool.name] ?? tool.name}</span>
        <span className="tool-target">{toolTarget(tool.args)}</span>
        {tool.changes.map((change) => (
          <DiffCounts key={change.path} change={change} />
        ))}
        <span className={tool.status === 'done' ? 'visually-hidden' : 'tool-status'}>{t.tools.status[tool.status]}</span>
      </button>
      {tool.summary && (tool.status === 'error' || tool.status === 'denied') && (
        <p className="tool-summary">{tool.summary}</p>
      )}
      {preview && !open && <img className="tool-thumb" src={preview} alt={t.tools.imageAlt(1)} />}
      {open && <ToolDetail tool={tool} />}
    </li>
  )
})
