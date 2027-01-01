import { useEffect, useState } from 'react'
import { t } from '../../strings'
import { MorphIcon } from '../icons/Icon'

export function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false)

  useEffect(() => {
    if (!copied) return
    const timer = setTimeout(() => setCopied(false), 1600)
    return () => clearTimeout(timer)
  }, [copied])

  return (
    <button
      type="button"
      className="copy-button"
      onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
    >
      <MorphIcon names={['copy', 'check']} active={copied} />
      <span aria-live="polite">{copied ? t.code.copied : t.code.copy}</span>
    </button>
  )
}
