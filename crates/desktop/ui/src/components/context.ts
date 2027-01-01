import { createContext, useContext, useSyncExternalStore } from 'react'
import type { State, Store } from '../state/store'

export const StoreContext = createContext<Store | null>(null)

export function useStore(): Store {
  const store = useContext(StoreContext)
  if (!store) throw new Error('store missing')
  return store
}

export function useAppState(): State {
  const store = useStore()
  return useSyncExternalStore(store.subscribe, store.getState)
}
