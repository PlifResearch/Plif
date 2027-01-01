import { useState } from 'react'
import type { Permission } from '../../bridge/contract'
import type { Session } from '../../state/store'
import { t } from '../../strings'
import { Menu } from '../common/Menu'
import { useAppState, useStore } from '../context'
import { EffortControl } from '../effort/EffortControl'
import { Icon } from '../icons/Icon'

const modes: Permission[] = ['read_only', 'plan', 'auto', 'bypass']

export function PermissionMenu({ session }: { session: Session | null }) {
  const store = useStore()
  const { menu, preferences } = useAppState()
  const permission = session?.info.permission ?? preferences.permission
  const busy = session?.conversation.running ?? false
  return (
    <Menu
      label={`${t.composer.permission}: ${t.permissions[permission].name}`}
      trigger={
        <>
          <Icon name="shield" />
          <span className={permission === 'bypass' ? 'chip-warning' : undefined}>{t.permissions[permission].name}</span>
        </>
      }
      options={modes
        .filter((mode) => session || mode !== 'bypass')
        .map((mode) => ({ value: mode, label: t.permissions[mode].name, hint: t.permissions[mode].hint }))}
      selected={permission}
      open={menu === 'permissions'}
      onOpen={(open) => store.setMenu(open ? 'permissions' : null)}
      onChoose={(value) => void store.setPermission(value as Permission)}
      disabled={busy}
      footer={
        session && (
          <button
            type="button"
            role="switch"
            aria-checked={session.info.sandbox}
            className="switch-row"
            disabled={session.info.permission !== 'auto'}
            title={t.composer.sandboxHint}
            onClick={() => void store.toggleSandbox()}
          >
            <span>
              <span className="option-name">{t.composer.sandbox}</span>
              <span className="option-hint">{t.composer.sandboxHint}</span>
            </span>
            <span className="switch" aria-hidden="true" />
          </button>
        )
      }
    />
  )
}

export function ModelMenus({ session }: { session: Session | null }) {
  const store = useStore()
  const { app, menu, homeChoice } = useAppState()
  const [custom, setCustom] = useState('')
  const busy = session?.conversation.running ?? false
  const model = session?.info.model ?? homeChoice.model ?? app?.model ?? ''
  const choose = (value: string) => {
    if (session) void store.setModel(value)
    else store.setHomeChoice({ model: value })
  }

  return (
    <>
      <Menu
        label={`${t.composer.model}: ${model}`}
        trigger={<span className="model-name">{model}</span>}
        options={[...new Set([model, ...(app?.models ?? [])])].map((name) => ({ value: name, label: name }))}
        selected={model}
        open={menu === 'model'}
        onOpen={(open) => store.setMenu(open ? 'model' : null)}
        onChoose={choose}
        disabled={busy}
        end
        footer={
          <input
            type="text"
            className="field"
            aria-label={t.composer.modelPlaceholder}
            placeholder={t.composer.modelPlaceholder}
            value={custom}
            onChange={(event) => setCustom(event.target.value)}
            onKeyDown={(event) => {
              if (event.key !== 'Enter' || !custom.trim()) return
              store.setMenu(null)
              setCustom('')
              choose(custom.trim())
            }}
          />
        }
      />
      <EffortControl session={session} />
    </>
  )
}
