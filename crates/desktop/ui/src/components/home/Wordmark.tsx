import { useEffect, useRef } from 'react'
import { t } from '../../strings'
import { reducedMotion } from '../icons/motion'
import { drawWord, wordHeight as height, wordWidth as width } from './word'

const bayer = [
  [0, 8, 2, 10],
  [12, 4, 14, 6],
  [3, 11, 1, 9],
  [15, 7, 13, 5],
]
const shown = 0.64
const cell = 3
const duration = 240

export function Wordmark({ palette }: { palette: string }) {
  const ref = useRef<HTMLCanvasElement>(null)

  useEffect(() => {
    const canvas = ref.current
    const context = canvas?.getContext('2d')
    if (!canvas || !context) return
    let frame = 0
    let cancelled = false
    const ratio = window.devicePixelRatio || 1
    canvas.width = width * ratio
    canvas.height = height * ratio

    void document.fonts.load("600 80px 'Montserrat Variable'").then(() => {
      if (cancelled) return
      const color = getComputedStyle(canvas).color
      const mask = document.createElement('canvas')
      mask.width = width
      mask.height = height
      const probe = mask.getContext('2d', { willReadFrequently: true })
      if (!probe) return
      drawWord(probe, '#000')
      const alpha = probe.getImageData(0, 0, width, height).data
      const paint = (progress: number) => {
        context.setTransform(ratio, 0, 0, ratio, 0, 0)
        context.clearRect(0, 0, width, height)
        if (progress >= 1) return drawWord(context, color)
        context.fillStyle = color
        for (let y = 0; y < height; y += cell) {
          for (let x = 0; x < width; x += cell) {
            const covered = (alpha[((y + 1) * width + x + 1) * 4 + 3] ?? 0) > 127
            const threshold = (bayer[(y / cell) % 4]?.[(x / cell) % 4] ?? 0) + 0.5
            const local = progress * 1.6 - (x / width) * 0.6
            if (covered && local * 16 > threshold) context.fillRect(x, y, cell, cell)
          }
        }
      }
      if (reducedMotion()) return paint(1)
      let started: number | null = null
      const step = (now: number) => {
        started ??= now
        const progress = Math.min(1, (now - started) / duration)
        paint(progress)
        if (progress < 1) frame = requestAnimationFrame(step)
      }
      frame = requestAnimationFrame(step)
    })

    return () => {
      cancelled = true
      cancelAnimationFrame(frame)
    }
  }, [palette])

  return (
    <h1 className="wordmark">
      <canvas ref={ref} style={{ width: width * shown, height: height * shown }} role="img" aria-label={t.appName} />
    </h1>
  )
}
