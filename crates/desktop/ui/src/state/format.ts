const compact = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 1, notation: 'compact' })
const whole = new Intl.NumberFormat('pt-BR')

export const formatCompact = (value: number) => compact.format(value)
export const formatNumber = (value: number) => whole.format(value)
export const baseName = (path: string) => path.replace(/[\\/]+$/, '').split(/[\\/]/).at(-1) ?? path

export function shortNames(paths: string[]): string[] {
  const names = paths.map(baseName)
  return names.map((name, index) => (names.indexOf(name) === names.lastIndexOf(name) ? name : (paths[index] ?? name)))
}

export function age(updated: number, now: number): [number, 'now' | 'minutes' | 'hours' | 'days' | 'weeks'] {
  const minutes = Math.floor(Math.max(0, now - updated) / 60_000)
  if (minutes < 1) return [0, 'now']
  if (minutes < 60) return [minutes, 'minutes']
  if (minutes < 1440) return [Math.floor(minutes / 60), 'hours']
  if (minutes < 10080) return [Math.floor(minutes / 1440), 'days']
  return [Math.floor(minutes / 10080), 'weeks']
}
