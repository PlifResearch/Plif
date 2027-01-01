import { useEffect, useRef } from 'react'
import type { Suggestion } from './suggestions'

export function SuggestionList({
  items,
  selected,
  status,
  onPick,
}: {
  items: Suggestion[]
  selected: number
  status: string | null
  onPick: (item: Suggestion) => void
}) {
  const list = useRef<HTMLUListElement>(null)

  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [selected])

  return (
    <ul className="popover suggestions" role="listbox" id="suggestions" ref={list}>
      {status && <li className="suggestion-status">{status}</li>}
      {items.map((item, index) => (
        <li key={item.id} role="presentation">
          {items[index - 1]?.group !== item.group && <span className="suggestion-group">{item.group}</span>}
          <div
            role="option"
            id={`suggestion-${index}`}
            aria-selected={index === selected}
            className="option row"
            onMouseDown={(event) => {
              event.preventDefault()
              onPick(item)
            }}
          >
            <span className={item.kind === 'skill' ? 'option-name' : 'option-name mono'}>{item.label}</span>
            <span className="option-hint">{item.hint}</span>
          </div>
        </li>
      ))}
    </ul>
  )
}
