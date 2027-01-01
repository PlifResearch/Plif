import type { AgentStatus } from '../../bridge/contract'
import { t } from '../../strings'
import { Icon, type IconName } from '../icons/Icon'

const icons: Record<AgentStatus, IconName> = {
  queued: 'running',
  running: 'running',
  waiting: 'clock',
  completed: 'check',
  failed: 'alert',
  stopped: 'denied',
}

export function StatusMark({ status, named = false }: { status: AgentStatus; named?: boolean }) {
  return (
    <span className={`agent-mark is-${status}`}>
      <Icon name={icons[status]} spin={status === 'running'} />
      <span className={named ? undefined : 'visually-hidden'}>{t.workflow.status[status]}</span>
    </span>
  )
}
