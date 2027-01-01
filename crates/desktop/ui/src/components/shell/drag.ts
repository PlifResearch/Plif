import type { MouseEvent } from 'react'
import type { Bridge } from '../../bridge/bridge'

export function dragHandlers(bridge: Bridge) {
  return {
    onMouseDown: (event: MouseEvent) => {
      if (event.button !== 0 || (event.target as HTMLElement).closest('button, input, a, textarea, [role="menu"]')) return
      if (event.detail === 2) bridge.window.toggleMaximize()
      else bridge.window.startDragging()
    },
  }
}
