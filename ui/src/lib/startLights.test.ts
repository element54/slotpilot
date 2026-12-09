import { describe, expect, it } from 'vitest'
import { isCountingDown, lightsTone, lightsSize } from './startLights'
import type { StartLights } from './protocol'

const red = (count: number): StartLights => ({ red: count, green: false, yellow: false })
const green: StartLights = { red: 0, green: true, yellow: false }
const yellow: StartLights = { red: 0, green: false, yellow: true }

describe('start lights', () => {
  it('count down while a red light is on', () => {
    expect(isCountingDown(null)).toBe(false)
    expect(isCountingDown(red(1))).toBe(true)
    expect(isCountingDown(green)).toBe(false)
    expect(isCountingDown(yellow)).toBe(false)
  })

  it('beep for every red light that comes on', () => {
    expect(lightsTone(null, red(1))).toBe('red')
    expect(lightsTone(red(1), red(2))).toBe('red')
    expect(lightsTone(red(5), red(5))).toBeNull()
    // Two lights at once after a missed update: one beep.
    expect(lightsTone(red(2), red(4))).toBe('red')
  })

  it('sound the start when the lights go out', () => {
    expect(lightsTone(red(5), green)).toBe('go')
    expect(lightsTone(red(5), null)).toBeNull()
    expect(lightsTone(green, green)).toBeNull()
    // A view that joins after the start does not sound it.
    expect(lightsTone(null, green)).toBeNull()
  })

  it('stay silent for a pause', () => {
    expect(lightsTone(null, yellow)).toBeNull()
    expect(lightsTone(red(3), yellow)).toBeNull()
  })
})

describe('lightsSize', () => {
  const counting: StartLights = { red: 3, green: false, yellow: false }
  const green: StartLights = { red: 0, green: true, yellow: false }
  const yellow: StartLights = { red: 0, green: false, yellow: true }

  it('shows the countdown and green big on the whole screen in every live design', () => {
    for (const design of ['tv', 'tower', 'cockpit', 'columns', 'phone', 'sport', 'chrono', 'vintage'] as const) {
      expect(lightsSize(design, counting)).toBe('large')
      expect(lightsSize(design, green)).toBe('large')
    }
  })

  it('keeps yellow during a pause small, so the standings stay readable', () => {
    expect(lightsSize('tv', yellow)).toBe('compact')
    expect(lightsSize('tower', yellow)).toBe('compact')
  })

  it('shows no lights in the analysis of a saved result', () => {
    for (const lights of [counting, green, yellow]) {
      expect(lightsSize('analysis', lights)).toBeNull()
    }
  })
})
