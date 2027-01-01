import { common, createLowlight } from 'lowlight'
import type { ReactNode } from 'react'

const lowlight = createLowlight(common)

type Node = ReturnType<typeof lowlight.highlight>['children'][number]

function render(node: Node, key: number): ReactNode {
  if (node.type === 'text') return node.value
  if (node.type !== 'element') return null
  const classes = node.properties['className']
  return (
    <span key={key} className={Array.isArray(classes) ? classes.join(' ') : undefined}>
      {node.children.map((child, index) => render(child as Node, index))}
    </span>
  )
}

const highlightLimit = 60_000

export function highlight(code: string, language: string): ReactNode {
  if (!language || code.length > highlightLimit || !lowlight.registered(language)) return code
  return lowlight.highlight(language, code).children.map(render)
}
