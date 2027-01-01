import { useEffect, useRef, type ReactNode } from 'react'
import { Icon } from '../icons/Icon'

export type MenuOption = { value: string; label: string; hint?: string }

export function Menu({
  label,
  trigger,
  options,
  selected,
  open,
  onOpen,
  onChoose,
  disabled = false,
  end = false,
  footer,
}: {
  label: string
  trigger: ReactNode
  options: MenuOption[]
  selected: string
  open: boolean
  onOpen: (open: boolean) => void
  onChoose: (value: string) => void
  disabled?: boolean
  end?: boolean
  footer?: ReactNode
}) {
  const root = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!open) return
    const items = root.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]')
    const current = [...(items ?? [])].find((item) => item.getAttribute('aria-checked') === 'true')
    ;(current ?? items?.[0])?.focus()
    const outside = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) onOpen(false)
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const move = (step: number) => {
    const items = [...(root.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])]
    const index = items.indexOf(document.activeElement as HTMLElement)
    items[(index + step + items.length) % items.length]?.focus()
  }

  return (
    <div
      className="menu-root"
      ref={root}
      onKeyDown={(event) => {
        if (!open) return
        if (event.key === 'Escape') {
          event.stopPropagation()
          onOpen(false)
          root.current?.querySelector<HTMLElement>('.chip')?.focus()
        } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault()
          move(event.key === 'ArrowDown' ? 1 : -1)
        } else if (event.key === 'Tab') {
          onOpen(false)
        }
      }}
    >
      <button
        type="button"
        className="chip"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={label}
        disabled={disabled}
        onClick={() => onOpen(!open)}
      >
        {trigger}
        <Icon name="chevronDown" />
      </button>
      {open && (
        <div className={end ? 'popover menu end' : 'popover menu'} role="menu" aria-label={label}>
          {options.map((option) => (
            <button
              type="button"
              role="menuitemradio"
              aria-checked={option.value === selected}
              className="option"
              key={option.value}
              onClick={() => {
                onOpen(false)
                root.current?.querySelector<HTMLElement>('.chip')?.focus()
                onChoose(option.value)
              }}
            >
              <span className="option-name">{option.label}</span>
              {option.hint && <span className="option-hint">{option.hint}</span>}
            </button>
          ))}
          {footer}
        </div>
      )}
    </div>
  )
}
