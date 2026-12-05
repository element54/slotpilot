import { describe, expect, it } from 'vitest'
import { laneName } from './lanes'

const lanes = [
  { name: 'Left', color: '#3b82f6' },
  { name: null, color: '#ef4444' },
]
const fallback = (number: number) => `Lane ${number}`

describe('laneName', () => {
  it('uses the name from the track profile', () => {
    expect(laneName(lanes, 0, fallback)).toBe('Left')
  })

  it('falls back to the lane number, counting from 1', () => {
    expect(laneName(lanes, 1, fallback)).toBe('Lane 2')
    expect(laneName(lanes, 5, fallback)).toBe('Lane 6')
  })
})
