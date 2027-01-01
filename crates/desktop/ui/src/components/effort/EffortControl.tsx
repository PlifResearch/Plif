import { useEffect, useRef, useState } from 'react'
import { ladder, plif } from '../../state/effort'
import { effortOf, type Point, type Session } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'
import { effortName, EffortSlider } from './EffortSlider'

export function EffortControl({ session }: { session: Session | null }) {
  const store = useStore()
  const state = useAppState()
  const root = useRef<HTMLDivElement>(null)
  const panel = useRef<HTMLDivElement>(null)
  const efforts = state.app?.efforts ?? []
  const levels = ladder(efforts)
  const current = effortOf(state)
  const open = state.menu === 'effort'
  const busy = session?.conversation.running ?? false
  const [preview, setPreview] = useState<string | null>(null)
  const shown = preview ?? current
  const canUnlock = efforts.includes(plif)

  useEffect(() => {
    if (!open) return
    setPreview(null)
    panel.current?.querySelector<HTMLElement>('[role="slider"]')?.focus()
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) store.setMenu(null)
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  if (levels.length === 0) return null

  const chip = () => root.current?.querySelector<HTMLElement>('.chip')

  const shake = (amount: number) => {
    const element = panel.current
    if (!element) return
    const strength = amount * amount * 2.4
    element.style.transform = strength
      ? `translate(${Math.sin(performance.now() / 17) * strength}px, ${Math.cos(performance.now() / 23) * strength * 0.5}px)`
      : ''
  }

  const choose = (level: string | null, origin?: Point) => {
    if (current === plif && origin) store.giveOrigin(origin)
    void store.chooseEffort(level)
  }

  const unlock = (origin: Point) => {
    store.giveOrigin(origin)
    store.setMenu(null)
    chip()?.focus()
    void store.chooseEffort(plif)
  }

  return (
    <div
      className="effort-root"
      ref={root}
      onKeyDown={(event) => {
        if (!open || (event.key !== 'Escape' && event.key !== 'Tab')) return
        if (event.key === 'Escape') {
          event.stopPropagation()
          store.setMenu(null)
          chip()?.focus()
        }
      }}
    >
      <button
        type="button"
        className={current === plif ? 'chip effort-chip is-plif' : 'chip effort-chip'}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`${t.effort.label}: ${effortName(current)}`}
        title={current === plif ? t.effort.cost : undefined}
        disabled={busy}
        onClick={() => store.setMenu(open ? null : 'effort')}
      >
        {current === plif ? (
          <>
            <span className="orb-dot" aria-hidden="true" />
            <span className="effort-name">{t.effort.levels[plif]}</span>
          </>
        ) : (
          <span className="effort-name">
            <span className="quiet">{t.effort.label}</span> {current === null ? t.composer.effortDefault : effortName(current)}
          </span>
        )}
        <Icon name="chevronDown" />
      </button>
      {open && (
        <div className="effort-anchor">
          <div ref={panel} className="popover effort-panel" role="dialog" aria-label={t.effort.title}>
            <div className="effort-head">
              <span className="quiet">{t.effort.label}</span>
              <strong className={shown === plif ? 'effort-value is-plif' : 'effort-value'}>{effortName(shown)}</strong>
              <span className="spacer" />
              <button
                type="button"
                className="effort-reset"
                title={t.effort.resetHint}
                aria-pressed={current === null}
                onClick={(event) => {
                  const box = event.currentTarget.getBoundingClientRect()
                  choose(null, { x: box.x + box.width / 2, y: box.y + box.height / 2 })
                }}
              >
                {t.effort.reset}
              </button>
            </div>
            <EffortSlider
              levels={levels}
              current={current}
              canUnlock={canUnlock}
              onChoose={choose}
              onUnlock={unlock}
              onPreview={setPreview}
              onShake={shake}
            />
            {canUnlock && <p className="effort-cost">{t.effort.cost}</p>}
          </div>
        </div>
      )}
    </div>
  )
}
