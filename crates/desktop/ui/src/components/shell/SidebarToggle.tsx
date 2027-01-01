import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'

export function SidebarToggle() {
  const store = useStore()
  const open = Boolean(useAppState().preferences.sidebar_open)
  const label = open ? t.sidebar.collapse : t.sidebar.expand
  return (
    <button type="button" className="icon-button" aria-label={label} title={label} onClick={store.toggleSidebar}>
      <Icon name="sidebar" />
    </button>
  )
}
