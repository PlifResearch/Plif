import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Wordmark } from '../home/Wordmark'
import { dragHandlers } from '../shell/drag'
import { WindowControls } from '../shell/WindowControls'
import { SetupForm } from './SetupForm'

export function SetupScreen() {
  const store = useStore()
  const { app, loadError, preferences } = useAppState()
  return (
    <div className="plain">
      <header className="bar" {...dragHandlers(store.bridge)}>
        <div className="bar-title" />
        {import.meta.env.DEV && store.bridge.demo && <span className="demo-tag">{t.demo}</span>}
        {app?.platform !== 'macos' && <WindowControls />}
      </header>
      <main className="plain-body">
        {app ? (
          <div className="setup-column">
            <header>
              <Wordmark palette={preferences.palette} />
              <h1>{t.setup.welcome}</h1>
            </header>
            <SetupForm />
          </div>
        ) : loadError ? (
          <div className="setup-column" role="alert">
            <p>{t.startFailed}</p>
            <p className="quiet">{loadError}</p>
            <button type="button" className="button" onClick={() => void store.start()}>
              {t.retry}
            </button>
          </div>
        ) : (
          <p className="quiet" role="status">
            {t.loading}
          </p>
        )}
      </main>
    </div>
  )
}
