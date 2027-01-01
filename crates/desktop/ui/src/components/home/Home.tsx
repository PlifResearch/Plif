import { projectName } from '../../state/store'
import { MetalWord } from '../../effects/MetalWord'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'
import { Wordmark } from './Wordmark'

export function Home() {
  const store = useStore()
  const { homeProject, preferences, world } = useAppState()
  return (
    <div className="home">
      <div className="home-column">
        {world === 'plif' ? (
          <MetalWord key={preferences.palette} scale={1.25} fallback={<Wordmark palette={preferences.palette} />} />
        ) : (
          <Wordmark palette={preferences.palette} />
        )}
        {homeProject ? (
          <h2 className="home-ask">
            {t.home.ask}{' '}
            <button type="button" title={homeProject} onClick={() => store.setMenu('project')}>
              {projectName(homeProject)}
            </button>
            ?
          </h2>
        ) : (
          <>
            <h2 className="home-ask">{t.home.askNoProject}</h2>
            <p className="quiet">{t.home.firstLead}</p>
            <button type="button" className="button primary" onClick={() => void store.pickProject()}>
              <Icon name="addProject" />
              {t.home.openFolder}
            </button>
          </>
        )}
        {world === 'plif' && (
          <p className="home-plif">
            {t.world.lead} <span>{t.world.cost}</span>
          </p>
        )}
      </div>
    </div>
  )
}
