import { useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react'
import { ShaderCanvas } from '../../effects/ShaderCanvas'
import type { ShaderHandle } from '../../effects/shader'
import { currentTones } from '../../effects/tone'
import { levelAt, plif, pullThreshold, stopPosition } from '../../state/effort'
import type { Point } from '../../state/store'
import { t } from '../../strings'
import { trackShader, zone } from './shader'
import { useLimiter, type Phase } from './useLimiter'

export const effortName = (level: string | null) =>
  level === null ? t.effort.byDefault : (t.effort.levels[level] ?? level)

export function EffortSlider({
  levels,
  current,
  canUnlock,
  onChoose,
  onUnlock,
  onPreview,
  onShake,
}: {
  levels: string[]
  current: string | null
  canUnlock: boolean
  onChoose: (level: string, origin: Point) => void
  onUnlock: (origin: Point) => void
  onPreview: (level: string | null) => void
  onShake: (amount: number) => void
}) {
  const root = useRef<HTMLDivElement>(null)
  const shader = useRef<ShaderHandle | null>(null)
  const inPlif = current === plif
  const chosen = current === null || inPlif ? -1 : levels.indexOf(current)
  const [draft, setDraft] = useState<number | null>(null)
  const [phase, setPhase] = useState<Phase>('rest')
  const [keys, setKeys] = useState(false)
  const stops = levels.length
  const top = stops - 1
  const index = draft ?? (chosen >= 0 ? chosen : inPlif ? top : Math.round(top / 2))
  const unset = draft === null && current === null
  const showPlif = inPlif && draft === null

  const width = () => root.current?.clientWidth ?? 0
  const trackWidth = () => width() - (canUnlock ? zone : 10)
  const plifAt = () => width() - zone / 2 + 4

  const point = (): Point => {
    const box = root.current!.getBoundingClientRect()
    return { x: box.left + motion.current.thumb, y: box.top + box.height / 2 }
  }

  const { motion, grab, held, broken } = useLimiter({
    trackWidth,
    plifAt,
    index,
    stops,
    inPlif: showPlif,
    paint: () => {
      onShake(motion.current.charge)
      const style = root.current?.style
      style?.setProperty('--thumb', `${motion.current.thumb}px`)
      shader.current?.redraw()
    },
    onPhase: setPhase,
    onBreak: () => onUnlock(point()),
  })

  const options = useMemo(
    () => ({
      fragment: trackShader,
      fps: 30,
      uniforms: () => {
        const tone = currentTones()
        const state = motion.current
        const track = trackWidth()
        return {
          uThumb: state.thumb < 0 ? 0 : state.thumb,
          uTrack: track,
          uCharge: state.charge,
          uTension: Math.min(1, state.tension),
          uFlash: state.flash,
          uPlif: Number(root.current?.dataset['plif'] === 'true'),
          uDefault: Number(root.current?.dataset['unset'] === 'true'),
          uStops: stops,
          uDark: tone.metalDark,
          uLight: tone.metalLight,
          uTint: tone.accent,
          uInk: tone.ink,
        }
      },
    }),
    [stops],
  )

  const preview = (next: number | null) => {
    setDraft(next)
    onPreview(next === null ? null : (levels[next] ?? null))
  }

  const commit = (next: number) => {
    const level = levels[next]
    if (level === undefined) return
    const origin = inPlif ? point() : null
    setDraft(null)
    onPreview(null)
    if (level !== current) onChoose(level, origin ?? point())
  }

  const follow = (event: PointerEvent<HTMLDivElement>) => {
    if (broken()) return
    const box = event.currentTarget.getBoundingClientRect()
    const x = event.clientX - box.left
    const track = trackWidth()
    const room = window.innerWidth - box.left - track - 6
    const threshold = Math.min(pullThreshold, Math.max(48, room))
    grab({ type: 'pointer', x: canUnlock || inPlif ? x : Math.min(x, track), threshold })
    if (inPlif && x > track + 8) preview(null)
    else preview(levelAt(Math.min(x, track), track, stops))
  }

  const release = () => {
    if (held() !== 'pointer') return
    grab({ type: 'rest' })
    if (broken()) return
    if (draft !== null) commit(draft)
  }

  const keyDown = (event: KeyboardEvent) => {
    const steps: Record<string, number> = {
      ArrowLeft: -1,
      ArrowDown: -1,
      ArrowRight: 1,
      ArrowUp: 1,
      Home: -stops,
      End: stops,
    }
    const move = steps[event.key]
    if (move === undefined) return
    event.preventDefault()
    event.stopPropagation()
    setKeys(true)
    if (broken()) return
    if (inPlif) {
      if (move < 0) commit(move === -1 ? top : 0)
      return
    }
    if (current === null && Math.abs(move) === 1) return commit(Math.min(top, Math.max(0, index + move)))
    if (move === 1 && index === top && canUnlock) {
      if (!event.repeat) grab({ type: 'key' })
      return
    }
    commit(Math.min(top, Math.max(0, index + move)))
  }

  const keyUp = () => {
    if (held() === 'key') grab({ type: 'rest' })
  }

  const atLimit = canUnlock && !inPlif && !unset && index === top
  const hint =
    phase === 'broke'
      ? t.effort.broke
      : phase === 'almost'
        ? t.effort.almost
        : phase === 'resisting'
          ? t.effort.resisting
          : showPlif
            ? t.effort.on
            : atLimit
              ? keys
                ? t.effort.limitKeys
                : t.effort.limit
              : t.effort.pickHint

  return (
    <div className="effort-slider">
      <div className="effort-ends">
        <span>{t.effort.faster}</span>
        <span>{t.effort.smarter}</span>
      </div>
      <div
        ref={root}
        className="effort-track"
        role="slider"
        tabIndex={0}
        aria-label={t.effort.title}
        aria-valuemin={0}
        aria-valuemax={canUnlock || inPlif ? stops : top}
        aria-valuenow={showPlif ? stops : index}
        aria-valuetext={effortName(showPlif ? plif : unset ? null : (levels[index] ?? null))}
        aria-describedby="effort-hint"
        data-plif={showPlif}
        data-unset={unset}
        onPointerDown={(event) => {
          if (event.button !== 0) return
          event.preventDefault()
          event.currentTarget.focus()
          event.currentTarget.setPointerCapture(event.pointerId)
          setKeys(false)
          follow(event)
        }}
        onPointerMove={(event) => held() === 'pointer' && follow(event)}
        onPointerUp={release}
        onPointerCancel={() => {
          grab({ type: 'rest' })
          preview(null)
        }}
        onKeyDown={keyDown}
        onKeyUp={keyUp}
        onBlur={keyUp}
      >
        <ShaderCanvas className="effort-canvas" options={options} handle={shader} />
        <span className="effort-fallback" aria-hidden="true">
          <span className="effort-fill" />
          {stops > 1 &&
            levels.map((level, i) => (
              <span key={level} className="effort-stop" style={{ left: `calc((100% - ${canUnlock ? zone : 10}px) * ${stopPosition(i, stops)})` }} />
            ))}
          <span className="effort-knob" />
        </span>
      </div>
      <p id="effort-hint" className="effort-hint" data-phase={phase} aria-live="polite">
        {hint}
      </p>
    </div>
  )
}
