import { useEffect, useState } from 'react'
import type { Conversation, Retry } from '../../state/conversation'
import { t } from '../../strings'
import { Orb } from '../../effects/Orb'
import { useAppState } from '../context'
import { Icon } from '../icons/Icon'

function Countdown({ retry }: { retry: Retry }) {
  const [left, setLeft] = useState(retry.delayMs)
  useEffect(() => {
    const end = Date.now() + retry.delayMs
    setLeft(retry.delayMs)
    const timer = setInterval(() => setLeft(Math.max(0, end - Date.now())), 250)
    return () => clearInterval(timer)
  }, [retry])
  return (
    <>
      <span>{t.conversation.retrying(retry.attempt, retry.maxAttempts, String(Math.ceil(left / 1000)))}</span>
      <span className="quiet">{retry.reason}</span>
    </>
  )
}

export function TurnStatus({ conversation }: { conversation: Conversation }) {
  const { running, retry, approvals, interactions } = conversation
  const { world } = useAppState()
  if (!running || approvals.length > 0 || interactions.length > 0) return null
  return (
    <p className={retry ? 'turn-status retrying' : 'turn-status'} role="status">
      {world === 'plif' && !retry ? <Orb size={26} busy /> : <Icon name="running" spin />}
      {retry ? <Countdown retry={retry} /> : <span className="quiet">{t.conversation.working}</span>}
    </p>
  )
}
