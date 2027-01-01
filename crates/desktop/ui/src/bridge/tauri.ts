import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import { openUrl } from '@tauri-apps/plugin-opener'
import type { Bridge } from './bridge'
import { EVENT_NAME, type PlifEnvelope } from './contract'

const report = (error: unknown) => console.error(error)

export const tauriBridge: Bridge = {
  demo: false,
  invoke: (name, args) => invoke(name, args),
  listen: (handler) => listen<PlifEnvelope>(EVENT_NAME, (event) => handler(event.payload)),
  pickFolder: () => open({ directory: true, multiple: false }),
  openExternal: (url) => openUrl(url),
  window: {
    minimize: () => void getCurrentWindow().minimize().catch(report),
    toggleMaximize: () => void getCurrentWindow().toggleMaximize().catch(report),
    close: () => void getCurrentWindow().close().catch(report),
    startDragging: () => void getCurrentWindow().startDragging().catch(report),
  },
}
