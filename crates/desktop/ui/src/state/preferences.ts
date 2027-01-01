import type { Preferences } from '../bridge/contract'

export const palettes = ['graphite', 'paper', 'night', 'clay'] as const
export const textSizes = ['small', 'normal', 'large', 'larger'] as const

export type Palette = (typeof palettes)[number]
export type TextSize = (typeof textSizes)[number]

const key = 'plif-desktop-preferences'
const modes = ['read_only', 'plan', 'auto'] as const

export const defaultPreferences: Preferences = {
  palette: 'graphite',
  text_size: 'normal',
  sidebar_open: null,
  expanded_projects: [],
  permission: 'auto',
  last_project: null,
}

export function cleanPreferences(saved: Partial<Preferences>): Preferences {
  return {
    palette: palettes.find((p) => p === saved.palette) ?? defaultPreferences.palette,
    text_size: textSizes.find((s) => s === saved.text_size) ?? defaultPreferences.text_size,
    sidebar_open: typeof saved.sidebar_open === 'boolean' ? saved.sidebar_open : null,
    expanded_projects: Array.isArray(saved.expanded_projects) ? saved.expanded_projects : [],
    permission: modes.find((m) => m === saved.permission) ?? defaultPreferences.permission,
    last_project: typeof saved.last_project === 'string' ? saved.last_project : null,
  }
}

export function cachedPreferences(): Preferences {
  try {
    return cleanPreferences(JSON.parse(localStorage.getItem(key) ?? '{}') as Partial<Preferences>)
  } catch {
    return defaultPreferences
  }
}

export function cachePreferences(preferences: Preferences) {
  globalThis.localStorage?.setItem(key, JSON.stringify(preferences))
}

export function applyLook({ palette, text_size }: Preferences) {
  if (!('document' in globalThis)) return
  document.documentElement.dataset['palette'] = palette
  document.documentElement.dataset['textSize'] = text_size
}
