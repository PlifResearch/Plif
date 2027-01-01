import { useState } from 'react'
import type { Content } from '../../bridge/contract'
import type { Tool } from '../../state/conversation'
import { formatArguments } from '../../state/tools'
import { t } from '../../strings'
import { DiffView } from './DiffView'
import { safeImage } from './images'

const limit = 80

function Output({ content }: { content: Content[] }) {
  const [all, setAll] = useState(false)
  const text = content.flatMap((c) => (c.type === 'text' ? [c.text] : [])).join('\n')
  const lines = text.split('\n')
  const images = content.flatMap((c) => {
    const source = c.type === 'image' ? safeImage(c) : null
    return source ? [source] : []
  })
  return (
    <>
      {text && (
        <pre className="output" tabIndex={0}>
          {all ? text : lines.slice(0, limit).join('\n')}
        </pre>
      )}
      {!all && lines.length > limit && (
        <button type="button" className="text-button" onClick={() => setAll(true)}>
          {t.tools.showAll(lines.length)}
        </button>
      )}
      {images.map((source, index) => (
        <img key={index} className="tool-image" src={source} alt={t.tools.imageAlt(index + 1)} />
      ))}
    </>
  )
}

export function ToolDetail({ tool }: { tool: Tool }) {
  const finished = !['pending', 'waiting', 'running'].includes(tool.status)
  return (
    <div className="tool-detail">
      {tool.changes.length > 0 && (
        <section aria-label={t.tools.changes}>
          {tool.changes.map((change) => (
            <div key={change.path}>
              <h4 className="detail-title mono">{change.path}</h4>
              <DiffView change={change} />
            </div>
          ))}
        </section>
      )}
      {tool.changes.length === 0 && (
        <>
          <h4 className="detail-title">{t.tools.arguments}</h4>
          <pre className="output" tabIndex={0}>
            {formatArguments(tool.args)}
          </pre>
        </>
      )}
      {finished && (
        <>
          <h4 className="detail-title">{t.tools.output}</h4>
          {tool.content.length > 0 ? <Output content={tool.content} /> : <p className="quiet">{t.tools.noOutput}</p>}
        </>
      )}
    </div>
  )
}
