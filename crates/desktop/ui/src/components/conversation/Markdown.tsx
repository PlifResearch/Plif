import { isValidElement, memo, type ReactNode } from 'react'
import ReactMarkdown, { type Components } from 'react-markdown'
import remarkGfm from 'remark-gfm'
import { t } from '../../strings'
import { useStore } from '../context'
import { splitBlocks } from './blocks'
import { CodeBlock } from './CodeBlock'

function ExternalLink({ href, children }: { href: string; children: ReactNode }) {
  const store = useStore()
  return (
    <a
      href={href}
      title={href}
      onClick={(event) => {
        event.preventDefault()
        if (/^https?:\/\//i.test(href)) void store.bridge.openExternal(href).catch(store.fail)
      }}
      onAuxClick={(event) => event.preventDefault()}
    >
      {children}
    </a>
  )
}

const components: Components = {
  pre({ children }) {
    if (!isValidElement<{ className?: string; children?: ReactNode }>(children)) return <pre>{children}</pre>
    const language = /language-([\w+#-]+)/.exec(children.props.className ?? '')?.[1] ?? ''
    return <CodeBlock code={String(children.props.children ?? '').replace(/\n$/, '')} language={language} />
  },
  a({ href, children }) {
    return <ExternalLink href={href ?? ''}>{children}</ExternalLink>
  },
  img({ alt, src }) {
    return <span className="external-image">{t.conversation.externalImage(alt ?? '', String(src ?? ''))}</span>
  },
  table({ children }) {
    return (
      <div className="table-scroll" tabIndex={0}>
        <table>{children}</table>
      </div>
    )
  },
}

const Block = memo(function Block({ source }: { source: string }) {
  return (
    <ReactMarkdown remarkPlugins={[remarkGfm]} components={components}>
      {source}
    </ReactMarkdown>
  )
})

export const Markdown = memo(function Markdown({ source, streaming = false }: { source: string; streaming?: boolean }) {
  return (
    <div className="markdown">
      {streaming ? splitBlocks(source).map((block, index) => <Block key={index} source={block} />) : <Block source={source} />}
    </div>
  )
})
