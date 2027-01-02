import { memo, useState } from 'react'
import type { Tool } from '../../state/conversation'
import { isSettled, partsOf, worstStatus } from '../../state/tools'
import { t } from '../../strings'
import { Icon } from '../icons/Icon'
import { EditedFiles } from './EditedFiles'
import { statusIcon, toolKind, type ToolKind } from './status'
import { ToolRow } from './ToolRow'

const kinds: ToolKind[] = ['search', 'read', 'edit', 'run', 'other']
const troubles = ['error', 'denied', 'interrupted'] as const

function done(tools: Tool[]): string {
  return kinds
    .flatMap((kind) => {
      const total = tools.filter((tool) => toolKind(tool.name) === kind).length
      return total > 0 ? [t.tools.did[kind](total)] : []
    })
    .join(', ')
}

function failed(tools: Tool[]): string {
  return troubles
    .flatMap((status) => {
      const total = tools.filter((tool) => tool.status === status).length
      return total > 0 ? [t.tools.groupCounts[status](total)] : []
    })
    .join(', ')
}

function Calls({ tools, finished }: { tools: Tool[]; finished: boolean }) {
  const [chosen, setChosen] = useState<boolean | null>(null)
  const collapsible = finished && tools.length > 1 && isSettled(tools)
  const open = !collapsible || (chosen ?? false)
  const worst = worstStatus(tools)
  const trouble = failed(tools)
  return (
    <>
      {collapsible && (
        <button type="button" className={`tool-row tool-group tool-${worst}`} aria-expanded={open} onClick={() => setChosen(!open)}>
          <Icon name={worst === 'done' ? 'widget' : statusIcon(worst)} />
          <span className="tool-verb">{done(tools)}</span>
          {trouble && <span className="tool-status">{trouble}</span>}
          <span className="disclosure">
            <Icon name="chevronRight" />
          </span>
        </button>
      )}
      {open && (
        <ul className={collapsible ? 'tool-list nested' : 'tool-list'}>
          {tools.map((tool) => (
            <ToolRow key={tool.callId} tool={tool} />
          ))}
        </ul>
      )}
    </>
  )
}

export const ToolGroup = memo(function ToolGroup({ tools, finished }: { tools: Tool[]; finished: boolean }) {
  return (
    <div className="tools">
      {partsOf(tools).map((part) => {
        const Part = part.edits ? EditedFiles : Calls
        return <Part key={part.tools[0]?.callId} tools={part.tools} finished={finished} />
      })}
    </div>
  )
})
