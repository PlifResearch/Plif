import { projectsView } from '../../state/projects'
import { openChats } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'
import { dragHandlers } from './drag'
import { ProjectNode } from './ProjectNode'
import { SidebarToggle } from './SidebarToggle'

export function Sidebar({ mac }: { mac: boolean }) {
  const store = useStore()
  const { sessions, projects, activeId, view, preferences } = useAppState()
  const entries = projectsView(projects, openChats(sessions))

  return (
    <nav className="sidebar" aria-label={t.sidebar.label}>
      <div className={mac ? 'bar mac' : 'bar'} {...dragHandlers(store.bridge)}>
        <SidebarToggle />
      </div>
      <div className="side-actions">
        <button type="button" className="side-row" aria-current={view === 'chat' && activeId === null} onClick={() => store.newChat()}>
          <Icon name="newChat" />
          {t.sidebar.newConversation}
        </button>
        <button type="button" className="side-row" aria-current={view === 'plugins'} onClick={() => store.showPlugins()}>
          <Icon name="plugins" />
          {t.sidebar.plugins}
        </button>
        <button type="button" className="side-row" onClick={() => void store.pickProject()}>
          <Icon name="addProject" />
          {t.sidebar.openProject}
        </button>
      </div>
      <div className="side-list">
        <h2 className="section-label">{t.sidebar.projects}</h2>
        {entries.length === 0 && <p className="side-empty">{t.sidebar.empty}</p>}
        <ul>
          {entries.map((project) => (
            <ProjectNode
              key={project.path}
              project={project}
              open={preferences.expanded_projects.includes(project.path)}
            />
          ))}
        </ul>
      </div>
      <button type="button" className="side-row side-foot" onClick={() => store.setOverlay('settings')}>
        <Icon name="settings" />
        {t.sidebar.settings}
      </button>
    </nav>
  )
}
