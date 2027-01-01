import '@fontsource-variable/rubik/wght.css'
import '@fontsource-variable/rubik/wght-italic.css'
import '@fontsource-variable/montserrat/wght.css'
import '@fontsource-variable/jetbrains-mono/wght.css'
import './styles/index.css'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import type { Bridge } from './bridge/bridge'
import { StoreContext } from './components/context'
import { applyLook, cachedPreferences } from './state/preferences'
import { Store } from './state/store'

async function chooseBridge(): Promise<Bridge> {
  if (import.meta.env.DEV && !('__TAURI_INTERNALS__' in window)) {
    return (await import('./bridge/demo')).createDemoBridge()
  }
  return (await import('./bridge/tauri')).tauriBridge
}

applyLook(cachedPreferences())

const root = document.getElementById('root')

if (root) {
  void chooseBridge().then((bridge) => {
    createRoot(root).render(
      <StrictMode>
        <StoreContext value={new Store(bridge)}>
          <App />
        </StoreContext>
      </StrictMode>,
    )
  })
}
