import { useEffect, useRef, useState, type KeyboardEvent } from 'react'
import { parentName } from '../../state/projects'
import { projectName } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'

export function ProjectPicker({ down = false }: { down?: boolean }) {
  const store = useStore()
  const { homeProject, projects, menu } = useAppState()
  const [query, setQuery] = useState('')
  const root = useRef<HTMLDivElement>(null)
  const open = menu === 'project'
  const matches = projects.filter((p) => p.name.toLowerCase().includes(query.trim().toLowerCase()))

  useEffect(() => {
    if (!open) return
    setQuery('')
    root.current?.querySelector('input')?.focus()
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) store.setMenu(null)
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const keys = (event: KeyboardEvent) => {
    if (!open) return
    if (event.key === 'Escape') {
      event.stopPropagation()
      store.setMenu(null)
      root.current?.querySelector<HTMLElement>('.chip')?.focus()
      return
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const items = [...(root.current?.querySelectorAll<HTMLElement>('.picker-item') ?? [])]
    const index = items.indexOf(document.activeElement as HTMLElement)
    const step = event.key === 'ArrowDown' ? 1 : -1
    items[index < 0 ? 0 : (index + step + items.length) % items.length]?.focus()
  }

  return (
    <div className="menu-root" ref={root} onKeyDown={keys}>
      <button
        type="button"
        className="chip"
        aria-haspopup="dialog"
        aria-expanded={open}
        title={homeProject || undefined}
        onClick={() => store.setMenu(open ? null : 'project')}
      >
        <Icon name="folder" />
        {homeProject ? projectName(homeProject) : t.home.chooseProject}
        <Icon name="chevronDown" />
      </button>
      {open && (
        <div className={down ? 'popover picker down' : 'popover picker'} role="dialog" aria-label={t.home.projectMenu}>
          <label className="picker-search">
            <Icon name="search" />
            <input
              type="text"
              aria-label={t.home.searchProjects}
              placeholder={t.home.searchProjects}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Enter' && matches[0]) {
                  event.preventDefault()
                  store.chooseProject(matches[0].path)
                }
              }}
            />
          </label>
          <ul>
            {matches.map((project) => (
              <li key={project.path}>
                <button
                  type="button"
                  className="picker-item"
                  aria-current={project.path === homeProject}
                  title={project.path}
                  onClick={() => store.chooseProject(project.path)}
                >
                  <Icon name="folder" />
                  <span className="side-name">{project.name}</span>
                  {projects.some((p) => p !== project && p.name === project.name) && (
                    <span className="quiet">{parentName(project.path)}</span>
                  )}
                  {project.path === homeProject && <Icon name="check" />}
                </button>
              </li>
            ))}
            {matches.length === 0 && projects.length > 0 && <li className="picker-empty">{t.home.noMatch}</li>}
          </ul>
          <button type="button" className="picker-item picker-add" onClick={() => void store.pickProject()}>
            <Icon name="addProject" />
            {t.home.openFolder}
          </button>
        </div>
      )}
    </div>
  )
}
