import { useRef, useState } from 'react'
import { t } from '../../strings'
import { useClaimFocus } from '../common/focus'
import { useStore } from '../context'
import { Markdown } from '../conversation/Markdown'

export function PlanCard({ id, path, markdown }: { id: number; path: string; markdown: string }) {
  const store = useStore()
  const [draft, setDraft] = useState(markdown)
  const [editing, setEditing] = useState(false)
  const [revision, setRevision] = useState<string | null>(null)
  const root = useRef<HTMLElement>(null)
  useClaimFocus(root, id)
  const approve = (clear: boolean) =>
    void store.answerInteraction(id, { type: 'approve', markdown: draft, clear })

  return (
    <section ref={root} className="request plan" tabIndex={-1} aria-label={t.plan.title}>
      <header className="plan-head">
        <h2>{t.plan.title}</h2>
        <span className="quiet mono">{path}</span>
        <button type="button" className="text-button" onClick={() => setEditing(!editing)}>
          {editing ? t.plan.preview : t.plan.edit}
        </button>
      </header>
      <div className="request-scroll" tabIndex={0}>
        {editing ? (
          <textarea className="field plan-editor" aria-label={t.plan.edit} value={draft} onChange={(e) => setDraft(e.target.value)} />
        ) : (
          <Markdown source={draft} />
        )}
      </div>
      {revision === null ? (
        <div className="request-actions">
          <button type="button" className="button primary" onClick={() => approve(false)}>
            {t.plan.approve}
          </button>
          <button type="button" className="button" onClick={() => approve(true)}>
            {t.plan.approveClear}
          </button>
          <button type="button" className="button" onClick={() => setRevision('')}>
            {t.plan.revise}
          </button>
          <button type="button" className="text-button" onClick={() => void store.answerInteraction(id, { type: 'cancel' })}>
            {t.plan.cancel}
          </button>
        </div>
      ) : (
        <form
          className="request-actions"
          onSubmit={(event) => {
            event.preventDefault()
            if (revision.trim()) void store.answerInteraction(id, { type: 'revise', text: revision.trim() })
          }}
        >
          <input
            type="text"
            className="field grow"
            autoFocus
            aria-label={t.plan.revise}
            placeholder={t.plan.revisePlaceholder}
            value={revision}
            onChange={(event) => setRevision(event.target.value)}
          />
          <button type="submit" className="button primary" disabled={!revision.trim()}>
            {t.plan.sendRevision}
          </button>
          <button type="button" className="button" onClick={() => setRevision(null)}>
            {t.back}
          </button>
        </form>
      )}
    </section>
  )
}
