import type { ReactNode } from 'react'
import type { PluginList } from '../../bridge/contract'
import { projectName } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon, type IconName } from '../icons/Icon'

function Section({
  title,
  lead,
  guide,
  guideLabel,
  empty,
  children,
}: {
  title: string
  lead: string
  guide: string
  guideLabel: string
  empty: string | null
  children: ReactNode
}) {
  const store = useStore()
  return (
    <section className="plugin-section">
      <header>
        <h3>{title}</h3>
        <button type="button" className="text-button" onClick={() => void store.showGuide(guide)}>
          {guideLabel}
        </button>
        <p className="quiet">{lead}</p>
      </header>
      {empty ? <p className="plugin-empty">{empty}</p> : <ul className="plugin-list">{children}</ul>}
    </section>
  )
}

function Entry({ icon, name, detail, state }: { icon: IconName; name: string; detail: string | null; state?: boolean }) {
  return (
    <li>
      <span className="plugin-icon">
        <Icon name={icon} />
      </span>
      <span className="plugin-text">
        <span>{name}</span>
        {detail && <span className="quiet">{detail}</span>}
      </span>
      {state !== undefined && (
        <span className={state ? 'plugin-state on' : 'plugin-state'}>{state ? t.plugins.on : t.plugins.off}</span>
      )}
    </li>
  )
}

function Lists({ list }: { list: PluginList }) {
  return (
    <>
      <Section
        title={t.plugins.skills}
        lead={t.plugins.skillsLead}
        guide="skills"
        guideLabel={t.plugins.skillsGuide}
        empty={list.skills.length === 0 ? t.plugins.noSkills : null}
      >
        {list.skills.map((skill) => (
          <Entry key={skill.id} icon="widget" name={skill.name} detail={skill.description} />
        ))}
      </Section>
      <Section
        title={t.plugins.servers}
        lead={t.plugins.serversLead}
        guide="mcp"
        guideLabel={t.plugins.serversGuide}
        empty={list.servers.length === 0 ? t.plugins.noServers : null}
      >
        {list.servers.map((server) => (
          <Entry key={server.name} icon="server" name={server.name} detail={server.detail} state={server.enabled} />
        ))}
      </Section>
    </>
  )
}

export function PluginsView() {
  const { plugins, homeProject, sessions, activeId } = useAppState()
  const project = sessions.find((s) => s.info.id === activeId)?.info.project ?? homeProject
  return (
    <div className="page">
      <div className="page-column">
        <header className="page-head">
          <h2>{t.plugins.title}</h2>
          <p className="quiet">{project ? t.plugins.leadProject(projectName(project)) : t.plugins.lead}</p>
        </header>
        {plugins.status === 'loading' && (
          <p className="turn-status" role="status">
            <Icon name="running" spin />
            {t.plugins.loading}
          </p>
        )}
        {plugins.status === 'failed' && (
          <p className="note note-error" role="alert">
            <Icon name="alert" />
            <span>
              {t.plugins.failed} {plugins.message}
            </span>
          </p>
        )}
        {plugins.status === 'ready' && <Lists list={plugins.list} />}
      </div>
    </div>
  )
}
