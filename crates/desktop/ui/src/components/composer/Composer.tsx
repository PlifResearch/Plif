import { useEffect, useLayoutEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from 'react'
import { insertMention } from '../../state/mentions'
import { emptyDraft, type Draft, type Session } from '../../state/store'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { ProjectPicker } from '../home/ProjectPicker'
import { Icon, MorphIcon } from '../icons/Icon'
import { safeImage } from '../tools/images'
import { ModelMenus, PermissionMenu } from './ComposerOptions'
import { readImage } from './images'
import { SuggestionList } from './SuggestionList'
import { useSuggestions, type Suggestion } from './suggestions'
import { Monitors, UsageMeter } from './UsageMeter'

export const composerId = 'composer-input'

export function Composer({ session }: { session: Session | null }) {
  const store = useStore()
  const { homeDraft, opening } = useAppState()
  const draft = session?.draft ?? homeDraft
  const id = session?.info.id ?? null
  const running = session?.conversation.running ?? false
  const area = useRef<HTMLTextAreaElement>(null)
  const picker = useRef<HTMLInputElement>(null)
  const [caret, setCaret] = useState(draft.text.length)
  const [selected, setSelected] = useState(0)
  const [dismissed, setDismissed] = useState<string | null>(null)
  const suggestions = useSuggestions(session, draft.text, caret)
  const open = dismissed !== suggestions.key && (suggestions.items.length > 0 || suggestions.status !== null)
  const empty = !draft.text.trim() && draft.images.length === 0
  const stopping = running && empty

  const change = (patch: Partial<Draft>) => store.setDraft(id, { ...emptyDraft, ...draft, ...patch })

  useEffect(() => setSelected(0), [suggestions.key])

  useEffect(() => area.current?.focus(), [id])

  useLayoutEffect(() => {
    const element = area.current
    if (!element) return
    const fit = () => {
      element.style.height = 'auto'
      element.style.height = `${element.scrollHeight}px`
    }
    fit()
    const observer = new ResizeObserver(() => requestAnimationFrame(fit))
    observer.observe(element)
    return () => observer.disconnect()
  }, [draft.text, running])

  const pick = (item: Suggestion) => {
    if (item.kind === 'command') {
      store.setDraft(id, { ...draft, text: item.value })
      void store.submit()
      return
    }
    if (!suggestions.at) return
    const next = insertMention(draft.text, suggestions.at, item.value)
    change({ text: next.draft, mentions: [...draft.mentions, { kind: item.kind, value: item.value }] })
    setCaret(next.caret)
    requestAnimationFrame(() => area.current?.setSelectionRange(next.caret, next.caret))
  }

  const keys = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    const count = suggestions.items.length
    if (open && event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      setDismissed(suggestions.key)
      return
    }
    if (open && count > 0) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault()
        setSelected((selected + (event.key === 'ArrowDown' ? 1 : count - 1)) % count)
        return
      }
      const item = suggestions.items[selected]
      const exact = item?.kind === 'command' && item.value === draft.text
      if (item && (event.key === 'Tab' || (event.key === 'Enter' && !event.shiftKey && !exact))) {
        event.preventDefault()
        pick(item)
        return
      }
    }
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      void store.submit()
    }
  }

  const paste = (event: ClipboardEvent<HTMLTextAreaElement>) => {
    if (attach(event.clipboardData.files)) event.preventDefault()
  }

  const attach = (list: FileList) => {
    const files = [...list].filter((file) => file.type.startsWith('image/'))
    if (files.length === 0) return false
    void Promise.all(files.map(readImage)).then((images) => {
      const accepted = images.flatMap((image) => (image ? [image] : []))
      if (accepted.length < files.length) store.toast(t.composer.attachImageFailed)
      const latest = (id === null ? store.getState().homeDraft : store.active?.draft) ?? draft
      store.setDraft(id, { ...latest, images: [...latest.images, ...accepted] })
    })
    return true
  }

  return (
    <div className="composer-area">
      {session && session.conversation.monitors > 0 && <Monitors conversation={session.conversation} />}
      {session && session.queue.length > 0 && (
        <ul className="queue" aria-label={t.composer.queued}>
          {session.queue.map((message, index) => (
            <li key={index}>
              <span className="quiet">{t.composer.queued}</span>
              <span className="queue-text">{message.text}</span>
              <button
                type="button"
                className="icon-button small"
                aria-label={t.composer.removeQueued}
                onClick={() => store.removeQueued(session.info.id, index)}
              >
                <Icon name="close" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {!session && (
        <div className="shelf">
          <ProjectPicker />
        </div>
      )}
      <div
        className="composer"
        onDragOver={(event) => event.preventDefault()}
        onDrop={(event) => {
          event.preventDefault()
          attach(event.dataTransfer.files)
        }}
      >
        {open && (
          <SuggestionList items={suggestions.items} selected={selected} status={suggestions.status} onPick={pick} />
        )}
        {draft.images.length > 0 && (
          <ul className="thumbs">
            {draft.images.map((image, index) => (
              <li key={index}>
                <img src={safeImage(image) ?? undefined} alt={t.conversation.imageAlt(index + 1)} />
                <button
                  type="button"
                  className="icon-button small"
                  aria-label={t.composer.removeImage}
                  onClick={() => change({ images: draft.images.filter((_, i) => i !== index) })}
                >
                  <Icon name="close" />
                </button>
              </li>
            ))}
          </ul>
        )}
        <textarea
          id={composerId}
          ref={area}
          rows={1}
          value={draft.text}
          aria-label={t.composer.label}
          aria-controls={open ? 'suggestions' : undefined}
          aria-activedescendant={open && suggestions.items.length > 0 ? `suggestion-${selected}` : undefined}
          placeholder={running ? t.composer.placeholderRunning : t.composer.placeholder}
          onChange={(event) => {
            change({ text: event.target.value })
            setCaret(event.target.selectionStart)
            setDismissed(null)
          }}
          onSelect={(event) => setCaret(event.currentTarget.selectionStart)}
          onKeyDown={keys}
          onPaste={paste}
        />
        <div className="composer-bar">
          <button
            type="button"
            className="icon-button"
            aria-label={t.composer.attach}
            title={t.composer.attach}
            onClick={() => picker.current?.click()}
          >
            <Icon name="attach" />
          </button>
          <input
            ref={picker}
            type="file"
            accept="image/png,image/jpeg,image/gif,image/webp"
            multiple
            hidden
            onChange={(event) => {
              if (event.target.files) attach(event.target.files)
              event.target.value = ''
            }}
          />
          <PermissionMenu session={session} />
          <span className="spacer" />
          {session && <UsageMeter conversation={session.conversation} />}
          <ModelMenus session={session} />
          <button
            type="button"
            className="send"
            aria-label={stopping ? t.composer.stop : running ? t.composer.queue : t.composer.send}
            title={stopping ? t.composer.stop : running ? t.composer.queue : t.composer.send}
            disabled={!running && (empty || opening)}
            onClick={() => {
              if (stopping) void store.interrupt()
              else void store.submit()
              area.current?.focus()
            }}
          >
            <MorphIcon names={['send', 'stop']} active={stopping} />
          </button>
        </div>
      </div>
    </div>
  )
}
