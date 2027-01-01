import { commandNames } from '../../state/commands'
import { t } from '../../strings'
import { Markdown } from '../conversation/Markdown'
import { Dialog } from '../common/Dialog'
import { useAppState, useStore } from '../context'
import { ShortcutList } from './ShortcutList'

export function HelpDialog() {
  const store = useStore()
  const { guide } = useAppState()
  if (guide) {
    return (
      <Dialog title={t.help.title} onClose={() => store.setOverlay(null)}>
        <Markdown source={guide} />
      </Dialog>
    )
  }
  return (
    <Dialog title={t.help.title} onClose={() => store.setOverlay(null)}>
      <section>
        <h3>{t.help.commands}</h3>
        <dl className="shortcuts">
          {commandNames.map((name) => (
            <div key={name}>
              <dt>{t.commands[name]}</dt>
              <dd>
                <kbd>{name}</kbd>
              </dd>
            </div>
          ))}
        </dl>
        <p className="quiet">{t.help.guides}</p>
      </section>
      <section>
        <h3>{t.help.keys}</h3>
        <ShortcutList />
      </section>
    </Dialog>
  )
}
