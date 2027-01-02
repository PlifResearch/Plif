import { useEffect } from 'react'
import { Composer } from './components/composer/Composer'
import { Dialog } from './components/common/Dialog'
import { focusComposerIfLost } from './components/common/focus'
import { useAppState, useStore } from './components/context'
import { Conversation } from './components/conversation/Conversation'
import { Home } from './components/home/Home'
import { Icon } from './components/icons/Icon'
import { SidePanel } from './components/panel/SidePanel'
import { PluginsView } from './components/plugins/PluginsView'
import { RequestDock } from './components/requests/RequestDock'
import { HelpDialog } from './components/settings/HelpDialog'
import { SettingsDialog } from './components/settings/SettingsDialog'
import { SetupForm } from './components/setup/SetupForm'
import { SetupScreen } from './components/setup/SetupScreen'
import { dragHandlers } from './components/shell/drag'
import { Sidebar } from './components/shell/Sidebar'
import { TopBar } from './components/shell/TopBar'
import { useShortcuts } from './components/shell/useShortcuts'
import { WorkflowView } from './components/workflows/WorkflowView'
import { Observatory } from './components/world/Observatory'
import { useWorld } from './components/world/useWorld'
import { Field } from './effects/Field'
import { t } from './strings'

function Toast() {
  const store = useStore()
  const { toast } = useAppState()
  useEffect(() => {
    if (!toast) return
    const timer = setTimeout(store.dismissToast, 6000)
    return () => clearTimeout(timer)
  }, [toast?.id])
  return (
    <div className="toast-region" role="status">
      {toast && (
        <div className="toast">
          <span>{toast.text}</span>
          <button type="button" className="icon-button small" aria-label={t.close} onClick={store.dismissToast}>
            <Icon name="close" />
          </button>
        </div>
      )}
    </div>
  )
}

export function App() {
  const store = useStore()
  const { app, overlay, sessions, activeId, view, preferences, world, workflowView } = useAppState()
  const session = sessions.find((s) => s.info.id === activeId) ?? null
  const workflow = workflowView ? session?.conversation.workflows[workflowView] : undefined

  useEffect(() => {
    const stop = store.start()
    return () => void stop.then((unlisten) => unlisten())
  }, [store])

  useShortcuts(store)

  useWorld()

  useEffect(focusComposerIfLost, [preferences.sidebar_open])

  if (!app || app.needs_setup) return <SetupScreen />

  const mac = app.platform === 'macos'
  const sidebar = Boolean(preferences.sidebar_open)
  const drag = dragHandlers(store.bridge)
  return (
    <div
      className={sidebar ? 'app with-sidebar' : 'app'}
      onMouseDown={(event) => event.target === event.currentTarget && drag.onMouseDown(event)}
    >
      {world === 'plif' && (
        <div className="field-layer" aria-hidden="true">
          <Field palette={preferences.palette} />
        </div>
      )}
      {sidebar && <Sidebar mac={mac} />}
      <div className="work">
        <TopBar session={view === 'chat' ? session : null} mac={mac} />
        <div className="work-body">
          <main className="main">
            {view === 'plugins' ? (
              <PluginsView />
            ) : workflow ? (
              <WorkflowView key={workflow.id} workflow={workflow} />
            ) : (
              <>
                {session ? <Conversation key={session.info.id} session={session} /> : <Home />}
                <div className="dock">
                  {session && <RequestDock session={session} />}
                  <Composer key={session?.info.id ?? 'home'} session={session} />
                </div>
              </>
            )}
          </main>
          {world === 'plif' && view === 'chat' && session && !session.panel.open && !workflow && <Observatory session={session} />}
          {view === 'chat' && session && <SidePanel key={session.info.id} session={session} />}
        </div>
      </div>
      <Toast />
      {overlay === 'settings' && <SettingsDialog />}
      {overlay === 'help' && <HelpDialog />}
      {overlay === 'setup' && (
        <Dialog title={t.setup.title} onClose={() => store.setOverlay(null)}>
          <SetupForm />
        </Dialog>
      )}
    </div>
  )
}
