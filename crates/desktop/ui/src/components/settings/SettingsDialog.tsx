import { palettes, textSizes } from '../../state/preferences'
import { t } from '../../strings'
import { Dialog } from '../common/Dialog'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'
import { ShortcutList } from './ShortcutList'

export function SettingsDialog() {
  const store = useStore()
  const { app, preferences } = useAppState()
  return (
    <Dialog title={t.settings.title} onClose={() => store.setOverlay(null)}>
      <fieldset className="swatches">
        <legend>{t.settings.palette}</legend>
        {palettes.map((palette) => (
          <label key={palette} className="swatch">
            <input
              type="radio"
              name="palette"
              checked={preferences.palette === palette}
              onChange={() => store.setPreferences({ palette })}
            />
            <span className="swatch-sample" data-palette={palette} aria-hidden="true">
              <span />
              <span />
            </span>
            <span>{t.settings.palettes[palette]}</span>
          </label>
        ))}
      </fieldset>
      <fieldset className="segmented">
        <legend>{t.settings.textSize}</legend>
        {textSizes.map((size) => (
          <label key={size}>
            <input
              type="radio"
              name="text-size"
              checked={preferences.text_size === size}
              onChange={() => store.setPreferences({ text_size: size })}
            />
            <span>{t.settings.sizes[size]}</span>
          </label>
        ))}
      </fieldset>
      <details className="disclose">
        <summary>
          <span className="disclosure">
            <Icon name="chevronRight" />
          </span>
          {t.settings.shortcuts}
        </summary>
        <ShortcutList />
      </details>
      <footer className="dialog-foot">
        <button type="button" className="button" onClick={() => store.setOverlay('setup')}>
          {t.settings.provider}
        </button>
        {app && <span className="quiet numbers">{t.settings.version(app.version)}</span>}
      </footer>
      <p className="credits">{t.settings.credits}</p>
    </Dialog>
  )
}
