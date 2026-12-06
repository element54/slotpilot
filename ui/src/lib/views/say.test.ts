import { describe, expect, it } from 'vitest'
import { defaultSay, formatSay, parseSay, sayKinds, toggleSay } from './say'

describe('say', () => {
  it('announces everything but every lap time by default', () => {
    expect(defaultSay).not.toContain('lap_completed')
    expect(defaultSay).toHaveLength(sayKinds.length - 1)
    expect(parseSay(null)).toEqual(defaultSay)
  })

  it('reads known kinds in list order and ignores the rest', () => {
    expect(parseSay('finished, race_started,bogus,race_started')).toEqual([
      'race_started',
      'finished',
    ])
  })

  it('means no announcement at all when empty', () => {
    expect(parseSay('')).toEqual([])
    expect(formatSay([])).toBe('')
  })

  it('leaves the defaults out of a link and reads back the rest', () => {
    expect(formatSay([...defaultSay].reverse())).toBeNull()
    const say = toggleSay(defaultSay, 'lap_completed')
    expect(say).toContain('lap_completed')
    expect(parseSay(formatSay(say))).toEqual(say)
  })

  it('includes the tones of the start lights, which are no race event', () => {
    expect(sayKinds).toContain('start_lights')
    expect(defaultSay).toContain('start_lights')
    expect(parseSay('start_lights')).toEqual(['start_lights'])
  })

  it('switches a kind on and off', () => {
    expect(toggleSay(['time_up'], 'race_started')).toEqual(['race_started', 'time_up'])
    expect(toggleSay(['race_started', 'time_up'], 'race_started')).toEqual(['time_up'])
  })
})
