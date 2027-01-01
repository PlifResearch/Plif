import { t } from '../../strings'
import { useStore } from '../context'
import { Icon, WindowIcon } from '../icons/Icon'

export function WindowControls() {
  const { bridge } = useStore()
  return (
    <div className="window-controls">
      <button type="button" aria-label={t.window.minimize} onClick={bridge.window.minimize}>
        <WindowIcon name="minimize" />
      </button>
      <button type="button" aria-label={t.window.maximize} onClick={bridge.window.toggleMaximize}>
        <WindowIcon name="maximize" />
      </button>
      <button type="button" className="window-close" aria-label={t.window.close} onClick={bridge.window.close}>
        <Icon name="close" />
      </button>
    </div>
  )
}
