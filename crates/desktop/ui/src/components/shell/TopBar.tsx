import type { PanelMode } from '../../state/panel'
import { projectName, sessionName, type Session } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon, type IconName } from '../icons/Icon'
import { dragHandlers } from './drag'
import { SidebarToggle } from './SidebarToggle'
import { WindowControls } from './WindowControls'

const functions: [PanelMode, IconName][] = [
  ['diff', 'branch'],
  ['browser', 'web'],
  ['editor', 'code'],
]

export function TopBar({ session, mac }: { session: Session | null; mac: boolean }) {
  const store = useStore()
  const sidebar = Boolean(useAppState().preferences.sidebar_open)
  return (
    <header className={mac && !sidebar ? 'bar topbar mac' : 'bar topbar'} {...dragHandlers(store.bridge)}>
      <SidebarToggle />
      {!sidebar && (
        <button
          type="button"
          className="icon-button"
          aria-label={t.sidebar.newConversation}
          title={t.sidebar.newConversation}
          onClick={() => store.newChat()}
        >
          <Icon name="newChat" />
        </button>
      )}
      <div className="bar-title">
        {session && (
          <>
            <span className="bar-folder" title={session.info.project}>
              <Icon name="folder" />
              {projectName(session.info.project)}
            </span>
            <span className="bar-slash" aria-hidden="true">
              /
            </span>
            <h1>{sessionName(session)}</h1>
          </>
        )}
      </div>
      {import.meta.env.DEV && store.bridge.demo && <span className="demo-tag">{t.demo}</span>}
      {session && (
        <div className="functions" role="group" aria-label={t.panel.functions}>
          {functions.map(([mode, icon]) => (
            <button
              key={mode}
              type="button"
              className="icon-button"
              aria-label={t.panel.names[mode]}
              aria-pressed={session.panel.open && session.panel.mode === mode}
              title={t.panel.names[mode]}
              onClick={() => store.choosePanel(mode)}
            >
              <Icon name={icon} />
            </button>
          ))}
        </div>
      )}
      {!mac && <WindowControls />}
    </header>
  )
}
