import { useEffect } from 'react'
import type { Store } from '../../state/store'
import { composerId } from '../composer/Composer'

export function useShortcuts(store: Store) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || store.getState().overlay) return
      const command = event.ctrlKey || event.metaKey
      const key = event.key.toLowerCase()
      const run = (action: () => void) => {
        event.preventDefault()
        action()
      }
      if (key === 'escape') {
        if (store.getState().menu) return run(() => store.setMenu(null))
        if (store.getState().workflowView) return run(() => store.openWorkflow(null))
        return void store.interrupt()
      }
      if (!command) return
      if (key === 'n') return run(() => store.newChat())
      if (key === 'o') return run(() => void store.pickProject())
      if (key === 'b') return run(event.shiftKey ? store.togglePanel : store.toggleSidebar)
      if (key === 'l') return run(() => document.getElementById(composerId)?.focus())
      if (key === 'm' && event.shiftKey) return run(() => store.cyclePermission())
      if (key === ',') return run(() => store.setOverlay('settings'))
      const session = /^[1-9]$/.test(key) ? store.getState().sessions[Number(key) - 1] : undefined
      if (session) run(() => store.select(session.info.id))
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [store])
}
