import { flushSync } from 'react-dom'
import { reducedMotion } from '../components/icons/motion'
import { currentTones, mix, type Rgb } from './tone'

export type Point = { x: number; y: number }

const cell = 5
const openTime = 1500
const closeTime = 620
const thresholds = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + 0.5) / 16)

const rgb = (c: Rgb) => c.map((v) => Math.round(Math.min(1, v) * 255))

function ring(origin: Point, reach: number, radius: () => number, fading: () => number) {
  const canvas = document.createElement('canvas')
  canvas.className = 'wave'
  canvas.setAttribute('aria-hidden', 'true')
  canvas.width = Math.ceil(innerWidth / cell)
  canvas.height = Math.ceil(innerHeight / cell)
  document.body.append(canvas)
  const context = canvas.getContext('2d')
  const tone = currentTones()
  const near = rgb(tone.metalLight)
  const far = rgb(tone.accent)
  const deep = rgb(mix(tone.accent, tone.ground, 0.55))
  let frame = 0

  const paint = () => {
    if (!context) return
    const image = context.createImageData(canvas.width, canvas.height)
    const front = radius()
    const strength = fading()
    const width = 90 + reach * 0.16 * Math.min(1, front / reach)
    for (let y = 0; y < canvas.height; y += 1) {
      for (let x = 0; x < canvas.width; x += 1) {
        const distance = Math.hypot((x + 0.5) * cell - origin.x, (y + 0.5) * cell - origin.y)
        const behind = front - distance
        if (behind < -36 || behind > width * 2.2) continue
        const ripple = 0.5 + 0.5 * Math.sin(distance / 26 - front / 60)
        const density =
          behind < 0
            ? (1 + behind / 36) * 0.55
            : behind < width * 0.3
              ? 1 - (behind / width) * 0.6
              : Math.max(0, 0.75 - behind / (width * 2.2)) * (0.45 + 0.55 * ripple)
        if (density * strength <= (thresholds[(y % 4) * 4 + (x % 4)] ?? 1)) continue
        const color = Math.abs(behind) < 22 ? near : behind < width * 0.9 ? far : deep
        image.data.set([color[0]!, color[1]!, color[2]!, 255], (y * canvas.width + x) * 4)
      }
    }
    context.putImageData(image, 0, 0)
    frame = requestAnimationFrame(paint)
  }
  paint()
  return () => {
    cancelAnimationFrame(frame)
    canvas.remove()
  }
}

const easeOut = (p: number) => 1 - (1 - p) ** 2.4

export async function runWave(origin: Point, opening: boolean, swap: () => void): Promise<void> {
  if (reducedMotion()) return swap()
  const reach = Math.hypot(Math.max(origin.x, innerWidth - origin.x), Math.max(origin.y, innerHeight - origin.y))
  const duration = opening ? openTime : closeTime
  let started = performance.now()
  const progress = () => Math.min(1, (performance.now() - started) / duration)
  const radius = () => reach * 1.08 * (opening ? easeOut(progress()) : 1 - easeOut(progress()))
  const root = document.documentElement

  if (!document.startViewTransition) {
    const stop = ring(origin, reach, radius, () => (opening ? 1 - progress() ** 3 : 0.8))
    swap()
    await new Promise((resolve) => setTimeout(resolve, duration))
    stop()
    return
  }

  let stop = () => {}
  root.dataset['wave'] = opening ? 'open' : 'close'
  const transition = document.startViewTransition(() => {
    flushSync(swap)
    started = performance.now()
    stop = ring(origin, reach, radius, () => (opening ? Math.min(1, (1 - progress()) * 3) : 0.75))
  })
  try {
    await transition.ready
    started = performance.now()
    const at = `at ${origin.x}px ${origin.y}px`
    const frames = Array.from({ length: 13 }, (_, i) => {
      const p = i / 12
      const size = reach * 1.08 * (opening ? easeOut(p) : 1 - easeOut(p))
      return { clipPath: `circle(${size}px ${at})` }
    })
    root.animate(frames, {
      duration,
      fill: 'both',
      pseudoElement: opening ? '::view-transition-new(root)' : '::view-transition-old(root)',
    })
    await new Promise((resolve) => setTimeout(resolve, duration))
    transition.skipTransition()
  } catch {
    await transition.finished.catch(() => {})
  } finally {
    stop()
    delete root.dataset['wave']
  }
}
