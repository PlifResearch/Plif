import { projectName, sessionName, type Session } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'
import { dragHandlers } from './drag'
import { SidebarToggle } from './SidebarToggle'
import { WindowControls } from './WindowControls'

export function TopBar({ session, mac }: { session: Session | null; mac: boolean }) {
  const store = useStore()
  const { panel, preferences } = useAppState()
  const sidebar = Boolean(preferences.sidebar_open)
  const changed = session ? Object.keys(session.conversation.changes).length : 0
  const label = panel ? t.panel.close : t.panel.open
  return (
    <header className={mac && !sidebar ? 'bar topbar mac' : 'bar topbar'} {...dragHandlers(store.bridge)}>
      {!sidebar && (
        <>
          <SidebarToggle />
          <button
            type="button"
            className="icon-button"
            aria-label={t.sidebar.newConversation}
            title={t.sidebar.newConversation}
            onClick={() => store.newChat()}
          >
            <Icon name="newChat" />
          </button>
        </>
      )}
      <div className="bar-title">
        {session && (
          <>
            <h1>{sessionName(session)}</h1>
            <span className="bar-meta" title={session.info.project}>
              <Icon name="folder" />
              {projectName(session.info.project)}
            </span>
            {session.info.branch && (
              <span className="bar-meta">
                <Icon name="branch" />
                {session.info.branch}
              </span>
            )}
          </>
        )}
      </div>
      {import.meta.env.DEV && store.bridge.demo && <span className="demo-tag">{t.demo}</span>}
      {session && (
        <button
          type="button"
          className="icon-button with-count"
          aria-label={label}
          aria-pressed={panel}
          title={label}
          onClick={store.togglePanel}
        >
          <Icon name="panel" />
          {changed > 0 && <span className="numbers">{changed}</span>}
        </button>
      )}
      {!mac && <WindowControls />}
    </header>
  )
}
