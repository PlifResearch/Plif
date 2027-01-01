import { useEffect, type RefObject } from 'react'
import { composerId } from '../composer/Composer'

export function focusComposerIfLost() {
  if (document.activeElement === document.body) document.getElementById(composerId)?.focus()
}

export function useClaimFocus(root: RefObject<HTMLElement | null>, key: number, selector?: string) {
  useEffect(() => {
    const active = document.activeElement
    const typing = active instanceof HTMLTextAreaElement && active.value !== ''
    const target = selector ? root.current?.querySelector<HTMLElement>(selector) : root.current
    if (!typing) target?.focus()
  }, [key])
}
