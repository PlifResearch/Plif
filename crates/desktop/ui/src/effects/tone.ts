export type Rgb = [number, number, number]

export function parseHex(value: string, fallback: Rgb = [0.5, 0.5, 0.5]): Rgb {
  const match = /^#([0-9a-f]{6})$/i.exec(value.trim())
  if (!match) return fallback
  const n = parseInt(match[1] ?? '', 16)
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255]
}

export function mix(a: Rgb, b: Rgb, amount: number): Rgb {
  return [a[0] + (b[0] - a[0]) * amount, a[1] + (b[1] - a[1]) * amount, a[2] + (b[2] - a[2]) * amount]
}

export type Tones = { ground: Rgb; ink: Rgb; accent: Rgb; metalDark: Rgb; metalLight: Rgb; light: boolean }

export function tones(): Tones {
  const style = getComputedStyle(document.documentElement)
  const read = (name: string) => parseHex(style.getPropertyValue(name))
  const ground = read('--ground')
  const ink = read('--ink')
  const accent = read('--accent')
  const light = ground[0] + ground[1] + ground[2] > 1.5
  return {
    ground,
    ink,
    accent,
    light,
    metalDark: light ? mix(ink, accent, 0.35) : mix(ground, ink, 0.22),
    metalLight: light ? mix(ink, accent, 0.75) : mix(ink, [1, 1, 1], 0.6),
  }
}

let cached: { key: string; tones: Tones } | null = null

export function currentTones(): Tones {
  const key = document.documentElement.dataset['palette'] ?? ''
  if (cached?.key !== key) cached = { key, tones: tones() }
  return cached.tones
}
