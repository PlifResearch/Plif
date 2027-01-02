import type { MouseEvent } from 'react'
import type { Tool } from '../../state/conversation'
import { shortNames } from '../../state/format'
import { editedPaths } from '../../state/tools'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'

const named = 3
const list = new Intl.ListFormat('pt-BR', { type: 'conjunction' })

export function EditedFiles({ tools }: { tools: Tool[] }) {
  const store = useStore()
  const paths = editedPaths(tools)
  const names = shortNames(paths)
  const words = paths.length > named + 1 ? [...names.slice(0, named), t.tools.moreFiles(paths.length - named)] : names
  let next = 0

  const open = (event: MouseEvent) => {
    const clicked = event.target instanceof Element ? event.target.closest<HTMLElement>('[data-path]') : null
    const path = clicked?.dataset['path'] ?? paths[0]
    if (path) store.openDiff(path)
  }

  return (
    <button type="button" className="tool-row edited" title={t.tools.seeDiff} onClick={open}>
      <Icon name="file" />
      <span className="edited-files">
        {t.tools.edited}{' '}
        {list.formatToParts(words).map((part, index) => {
          if (part.type === 'literal') return part.value
          const path = paths[next++]
          return (
            <span key={index} className="file-link" data-path={path} title={path}>
              {part.value}
            </span>
          )
        })}
      </span>
    </button>
  )
}
