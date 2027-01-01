import { useLayoutEffect } from 'react'
import { runWave } from '../../effects/wave'
import { plif, type World } from '../../state/effort'
import { effortOf } from '../../state/store'
import { useAppState, useStore } from '../context'

export function useWorld() {
  const store = useStore()
  const state = useAppState()
  const wanted: World = effortOf(state) === plif ? 'plif' : 'calm'

  useLayoutEffect(() => {
    if (!state.app || store.getState().world === wanted) return
    const swap = () => {
      document.documentElement.dataset['world'] = wanted
      store.setWorld(wanted)
    }
    const origin = store.takeOrigin()
    if (!origin) return swap()
    queueMicrotask(() => void runWave(origin, wanted === 'plif', swap))
  }, [wanted, state.app === null])
}
