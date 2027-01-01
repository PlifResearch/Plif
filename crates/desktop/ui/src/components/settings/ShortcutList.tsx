import { t } from '../../strings'

export function ShortcutList() {
  return (
    <dl className="shortcuts">
      {t.shortcuts.map(([keys, what]) => (
        <div key={keys}>
          <dt>{what}</dt>
          <dd>
            <kbd>{keys}</kbd>
          </dd>
        </div>
      ))}
    </dl>
  )
}
