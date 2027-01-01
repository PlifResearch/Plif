import { useEffect, useRef } from 'react'
import { chargeStep, pullThreshold, rubberBand, stopPosition, tensionOf } from '../../state/effort'
import { reducedMotion } from '../icons/motion'

export type Pull =
  | { type: 'rest' }
  | { type: 'pointer'; x: number; threshold: number }
  | { type: 'key' }

export type Motion = { thumb: number; speed: number; charge: number; tension: number; flash: number }

export type Phase = 'rest' | 'resisting' | 'almost' | 'broke'

const rampTime = 450
const flashTime = 320

export function useLimiter({
  trackWidth,
  plifAt,
  index,
  stops,
  inPlif,
  paint,
  onPhase,
  onBreak,
}: {
  trackWidth: () => number
  plifAt: () => number
  index: number
  stops: number
  inPlif: boolean
  paint: () => void
  onPhase: (phase: Phase) => void
  onBreak: () => void
}) {
  const motion = useRef<Motion>({ thumb: -1, speed: 0, charge: 0, tension: 0, flash: 0 })
  const pull = useRef<Pull>({ type: 'rest' })
  const view = useRef({ index, stops, inPlif, paint, onPhase, onBreak })
  const loop = useRef(0)
  const last = useRef(0)
  const phase = useRef<Phase>('rest')
  const keyExcess = useRef(0)
  const broken = useRef(false)
  view.current = { index, stops, inPlif, paint, onPhase, onBreak }

  const announce = (next: Phase) => {
    if (phase.current === next) return
    phase.current = next
    view.current.onPhase(next)
  }

  const target = () => {
    const { index, stops, inPlif } = view.current
    return inPlif ? plifAt() : stopPosition(index, stops) * trackWidth()
  }

  const step = (now: number) => {
    const elapsed = Math.min(48, now - (last.current || now - 16))
    last.current = now
    const state = motion.current
    const held = pull.current
    const width = trackWidth()
    let goal = target()
    let tension = 0
    let threshold = pullThreshold

    if (!broken.current && !view.current.inPlif) {
      if (held.type === 'pointer') {
        threshold = held.threshold
        tension = tensionOf(held.x - width, threshold)
        goal = held.x > width ? width + rubberBand(held.x - width) : Math.max(0, held.x)
      } else if (held.type === 'key') {
        keyExcess.current = Math.min(threshold, keyExcess.current + (threshold * elapsed) / rampTime)
        tension = tensionOf(keyExcess.current, threshold)
        goal = width + rubberBand(keyExcess.current)
      }
      state.charge = chargeStep(state.charge, tension, elapsed)
    } else if (held.type === 'pointer') {
      goal = Math.min(plifAt(), Math.max(0, held.x))
    }
    state.tension += (Math.max(tension, state.charge) - state.tension) * Math.min(1, elapsed / 60)

    if (state.thumb < 0 || reducedMotion()) {
      state.thumb = goal
      state.speed = 0
    } else {
      const stiffness = held.type === 'pointer' ? 0.6 : 0.19
      const damping = held.type === 'pointer' ? 0.4 : 0.73
      const frames = elapsed / 16.7
      state.speed = (state.speed + (goal - state.thumb) * stiffness * frames) * Math.pow(damping, frames)
      state.thumb += state.speed * frames
    }

    if (state.charge >= 1 && !broken.current) {
      broken.current = true
      state.flash = 0.001
      announce('broke')
    } else if (!broken.current) {
      announce(state.charge > 0.6 ? 'almost' : state.tension > 0.12 ? 'resisting' : 'rest')
    }

    if (state.flash > 0) {
      state.flash += elapsed / flashTime
      state.charge = Math.max(0, state.charge - elapsed / flashTime)
      if (state.flash >= 1) {
        state.flash = 0
        view.current.onBreak()
        return
      }
    }

    view.current.paint()
    const settled =
      held.type === 'rest' && state.flash === 0 && state.charge === 0 && state.tension < 0.01 &&
      Math.abs(goal - state.thumb) < 0.3 && Math.abs(state.speed) < 0.1
    loop.current = settled ? 0 : requestAnimationFrame(step)
  }

  const wake = () => {
    if (loop.current) return
    last.current = 0
    loop.current = requestAnimationFrame(step)
  }

  const grab = (next: Pull) => {
    if (next.type === 'rest') keyExcess.current = 0
    pull.current = next
    wake()
  }

  useEffect(
    () => () => {
      cancelAnimationFrame(loop.current)
      loop.current = 0
    },
    [],
  )
  useEffect(wake, [index, stops, inPlif])

  return { motion, grab, held: () => pull.current.type, broken: () => broken.current }
}
