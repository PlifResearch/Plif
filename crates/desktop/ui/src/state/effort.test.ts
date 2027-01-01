import { describe, expect, it } from 'vitest'
import { chargeStep, ladder, levelAt, pullLimit, pullThreshold, rubberBand, stopPosition, tensionOf } from './effort'

const hold = (excess: number, ms: number) => {
  let charge = 0
  for (let t = 0; t < ms; t += 16) charge = chargeStep(charge, tensionOf(excess), 16)
  return charge
}

describe('effort limiter', () => {
  it('keeps plif out of the ladder', () => {
    expect(ladder(['low', 'max', 'plif'])).toEqual(['low', 'max'])
  })

  it('resists more the further it is pulled and never passes the limit', () => {
    expect(rubberBand(0)).toBe(0)
    expect(rubberBand(40) - rubberBand(20)).toBeLessThan(rubberBand(20))
    expect(rubberBand(10_000)).toBeLessThan(pullLimit)
  })

  it('does not break on a flick or a small pull', () => {
    expect(hold(pullThreshold * 3, 200)).toBeLessThan(1)
    expect(hold(pullThreshold * 0.4, 5000)).toBe(0)
  })

  it('breaks when held past the end', () => {
    expect(hold(pullThreshold, 800)).toBe(1)
  })

  it('drains when released', () => {
    expect(chargeStep(0.8, 0, 1000)).toBe(0)
  })

  it('maps positions to levels', () => {
    expect(levelAt(-5, 200, 4)).toBe(0)
    expect(levelAt(140, 200, 4)).toBe(2)
    expect(levelAt(900, 200, 4)).toBe(3)
    expect(stopPosition(0, 1)).toBe(1)
  })
})
