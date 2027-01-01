import { memo } from 'react'
import { t } from '../../strings'
import { CopyButton } from '../common/CopyButton'
import { highlight } from './highlight'

export const CodeBlock = memo(function CodeBlock({ code, language }: { code: string; language: string }) {
  return (
    <figure className="code">
      <figcaption>
        <span>{language || t.code.plain}</span>
        <CopyButton text={code} />
      </figcaption>
      <pre tabIndex={0}>
        <code>{highlight(code, language)}</code>
      </pre>
    </figure>
  )
})
