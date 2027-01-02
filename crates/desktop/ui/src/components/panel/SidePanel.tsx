import { useEffect, useRef } from 'react'
import type { Session } from '../../state/store'
import { t } from '../../strings'
import { focusComposerIfLost } from '../common/focus'
import { ChangesPanel } from './ChangesPanel'

export function SidePanel({ session }: { session: Session }) {
  const { open, mode } = session.panel
  const root = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (open) return
    const focused = document.activeElement
    if (focused instanceof HTMLElement && root.current?.contains(focused)) focused.blur()
    focusComposerIfLost()
  }, [open])

  return (
    <div ref={root} className="panel" data-open={open || undefined} data-mode={mode} inert={!open}>
      <aside className="pane" aria-label={t.panel.names[mode]}>
        {mode === 'diff' ? (
          <ChangesPanel session={session} />
        ) : (
          <>
            <header className="pane-head">
              <h2>{t.panel.names[mode]}</h2>
            </header>
            <p className="pane-note">{t.panel.soon[mode]}</p>
          </>
        )}
      </aside>
    </div>
  )
}
