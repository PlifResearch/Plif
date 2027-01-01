import { useState, type FormEvent } from 'react'
import { t } from '../../strings'
import { useAppState, useStore } from '../context'
import { Icon } from '../icons/Icon'

export function SetupForm() {
  const store = useStore()
  const { app } = useAppState()
  const providers = app?.providers ?? []
  const [providerId, setProviderId] = useState(app?.provider || providers[0]?.id || '')
  const provider = providers.find((p) => p.id === providerId)
  const canKeepKey = app?.needs_setup === false && providerId === app.provider
  const [model, setModel] = useState(app?.model || provider?.models[0] || '')
  const [baseUrl, setBaseUrl] = useState('')
  const [apiKey, setApiKey] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)

  const submit = (event: FormEvent) => {
    event.preventDefault()
    const problem = !model.trim()
      ? t.setup.needModel
      : provider?.needs_base_url && !(canKeepKey && !baseUrl.trim()) && !/^https?:\/\/\S+$/.test(baseUrl.trim())
        ? t.setup.needBaseUrl
        : !apiKey.trim() && !canKeepKey
          ? t.setup.needKey
          : null
    setError(problem)
    if (problem) return
    setSaving(true)
    store
      .setup({
        provider: providerId,
        model: model.trim(),
        baseUrl: provider?.needs_base_url ? baseUrl.trim() || null : null,
        apiKey: apiKey.trim(),
      })
      .catch((failure: unknown) => setError(String(failure instanceof Error ? failure.message : failure)))
      .finally(() => setSaving(false))
  }

  return (
    <form className="setup" onSubmit={submit} noValidate>
      <fieldset>
        <legend>{t.setup.provider}</legend>
        <div className="providers">
        {providers.map((choice) => (
          <label key={choice.id} className="choice">
            <input
              type="radio"
              name="provider"
              checked={choice.id === providerId}
              onChange={() => {
                setProviderId(choice.id)
                setModel(choice.models[0] ?? '')
              }}
            />
            <span className="choice-label">{choice.label}</span>
          </label>
        ))}
        </div>
      </fieldset>
      <label className="stack">
        <span>{t.setup.model}</span>
        <input
          className="field mono"
          type="text"
          list="setup-models"
          spellCheck={false}
          placeholder={t.setup.modelPlaceholder}
          value={model}
          onChange={(event) => setModel(event.target.value)}
        />
        <datalist id="setup-models">
          {provider?.models.map((name) => <option key={name} value={name} />)}
        </datalist>
      </label>
      {provider?.needs_base_url && (
        <label className="stack">
          <span>{t.setup.baseUrl}</span>
          <input
            className="field mono"
            type="url"
            spellCheck={false}
            placeholder={t.setup.baseUrlPlaceholder}
            value={baseUrl}
            onChange={(event) => setBaseUrl(event.target.value)}
          />
        </label>
      )}
      <label className="stack">
        <span>{t.setup.apiKey}</span>
        <input
          className="field mono"
          type="password"
          autoComplete="off"
          spellCheck={false}
          value={apiKey}
          onChange={(event) => setApiKey(event.target.value)}
        />
        <span className="quiet">{canKeepKey ? t.setup.keepKey : t.setup.lead}</span>
      </label>
      {error && (
        <p className="note note-error" role="alert">
          <Icon name="alert" />
          <span>{error}</span>
        </p>
      )}
      <button type="submit" className="button primary" disabled={saving}>
        {saving ? t.setup.saving : t.setup.submit}
      </button>
    </form>
  )
}
