import { describe, expect, it } from 'vitest'
import { formatLapTime, formatRaceClock } from './format'

describe('formatLapTime', () => {
  it('shows seconds and milliseconds below a minute', () => {
    expect(formatLapTime(4_000)).toBe('4.000')
    expect(formatLapTime(12_345)).toBe('12.345')
    expect(formatLapTime(7)).toBe('0.007')
  })

  it('adds minutes from a minute', () => {
    expect(formatLapTime(64_321)).toBe('1:04.321')
    expect(formatLapTime(600_000)).toBe('10:00.000')
  })

  it('shows a dash when there is no time', () => {
    expect(formatLapTime(null)).toBe('–')
  })
})

describe('formatRaceClock', () => {
  it('shows minutes, seconds and tenths', () => {
    expect(formatRaceClock(0)).toBe('00:00.0')
    expect(formatRaceClock(141_400)).toBe('02:21.4')
    expect(formatRaceClock(141_499)).toBe('02:21.4')
  })

  it('adds hours from an hour', () => {
    expect(formatRaceClock(3_741_400)).toBe('1:02:21.4')
  })
})
