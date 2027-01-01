export const plif = 'plif'

export const pullThreshold = 110
export const pullLimit = 56
const chargeTime = 750
const drainTime = 320
const grip = 0.45

export type World = 'calm' | 'plif'

export function ladder(efforts: string[]): string[] {
  return efforts.filter((name) => name !== plif)
}

export function rubberBand(excess: number, limit = pullLimit): number {
  if (excess <= 0) return 0
  return (excess * limit * 0.55) / (limit + 0.55 * excess)
}

export function tensionOf(excess: number, threshold = pullThreshold): number {
  return Math.min(1, Math.max(0, excess / threshold))
}

export function chargeStep(charge: number, tension: number, elapsed: number): number {
  if (tension <= grip) return Math.max(0, charge - elapsed / drainTime)
  return Math.min(1, charge + (elapsed / chargeTime) * ((tension - grip) / (1 - grip)))
}

export function levelAt(x: number, width: number, stops: number): number {
  if (stops < 2 || width <= 0) return 0
  return Math.round(Math.min(1, Math.max(0, x / width)) * (stops - 1))
}

export function stopPosition(index: number, stops: number): number {
  return stops < 2 ? 1 : index / (stops - 1)
}
