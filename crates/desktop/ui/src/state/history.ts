import type { SavedMessage } from '../bridge/contract'
import { emptyConversation, type Conversation } from './conversation'
import { addUserMessage, reduce } from './reducer'

export function replay(history: SavedMessage[]): Conversation {
  const state = history.reduce<Conversation>(
    (current, message) =>
      message.type === 'user_message'
        ? addUserMessage(current, { ...message, kind: 'chat' })
        : reduce(current, message),
    emptyConversation,
  )
  if (!state.running) return state
  return reduce(state, { type: 'turn_ended', outcome: { type: 'completed' }, armed_monitors: 0 })
}
