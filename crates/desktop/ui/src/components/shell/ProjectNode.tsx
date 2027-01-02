import type { ProjectEntry } from '../../state/projects'
import { t } from '../../strings'
import { useStore } from '../context'
import { Icon } from '../icons/Icon'
import { ChatRow } from './ChatRow'

export function ProjectNode({ project, open }: { project: ProjectEntry; open: boolean }) {
  const store = useStore()
  return (
    <li className="project">
      <div className="side-item">
        <button
          type="button"
          className="side-row"
          aria-expanded={open}
          title={project.path}
          onClick={() => store.toggleProject(project.path)}
        >
          <span className="disclosure">
            <Icon name="chevronRight" />
          </span>
          <span className="side-name">{project.name}</span>
        </button>
        <span className="side-tools">
          <button
            type="button"
            className="icon-button small"
            aria-label={t.sidebar.removeProject(project.name)}
            title={t.sidebar.removeProject(project.name)}
            onClick={() => void store.removeProject(project.path)}
          >
            <Icon name="close" />
          </button>
          <button
            type="button"
            className="icon-button small"
            aria-label={t.sidebar.newIn(project.name)}
            title={t.sidebar.newIn(project.name)}
            onClick={() => {
              store.newChat(project.path)
              store.chooseProject(project.path)
            }}
          >
            <Icon name="newChat" />
          </button>
        </span>
      </div>
      {open && (
        <ul className="chats">
          {project.chats.length === 0 && <li className="side-empty">{t.sidebar.noChats}</li>}
          {project.chats.map((chat) => (
            <ChatRow key={chat.id} project={project.path} chat={chat} />
          ))}
        </ul>
      )}
    </li>
  )
}
