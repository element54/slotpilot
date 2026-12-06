import { describe, expect, it } from 'vitest'
import { chaosKey, SimKeys } from './simkeys'

describe('SimKeys', () => {
  it('reaches the sensor on key down and leaves it on key up', () => {
    const keys = new SimKeys()
    expect(keys.down('2', 4)).toEqual({ type: 'sim_pass', lane: 1 })
    expect(keys.up('2', 4)).toEqual({ type: 'sim_leave', lane: 1 })
  })

  it('ignores key repeats while a key is held', () => {
    const keys = new SimKeys()
    keys.down('1', 2)
    expect(keys.down('1', 2)).toBeNull()
    expect(keys.up('1', 2)).not.toBeNull()
    expect(keys.up('1', 2)).toBeNull()
  })

  it('ignores keys that are not lanes of the track', () => {
    const keys = new SimKeys()
    expect(keys.down('3', 2)).toBeNull()
    expect(keys.down('0', 8)).toBeNull()
    expect(keys.down('a', 8)).toBeNull()
    expect(keys.up('3', 2)).toBeNull()
  })

  it('lets every held car leave at once', () => {
    const keys = new SimKeys()
    keys.down('1', 4)
    keys.down('4', 4)
    expect(keys.releaseAll()).toEqual([
      { type: 'sim_leave', lane: 0 },
      { type: 'sim_leave', lane: 3 },
    ])
    expect(keys.releaseAll()).toEqual([])
    expect(keys.down('1', 4)).not.toBeNull()
  })
})

describe('chaosKey', () => {
  it('presses the chaos button of a lane with Shift and its digit, on any layout', () => {
    // Shift+1 types "!" on most layouts: the key code says which digit.
    expect(chaosKey('Digit1', true, 2)).toEqual({ type: 'sim_chaos', lane: 0 })
    expect(chaosKey('Numpad2', true, 2)).toEqual({ type: 'sim_chaos', lane: 1 })
  })

  it('presses a chaos button without a lane with Shift and 0', () => {
    expect(chaosKey('Digit0', true, 2)).toEqual({ type: 'sim_chaos' })
    expect(chaosKey('Numpad0', true, 2)).toEqual({ type: 'sim_chaos' })
  })

  it('ignores digits without Shift and lanes the track lacks', () => {
    expect(chaosKey('Digit1', false, 2)).toBeNull()
    expect(chaosKey('Digit3', true, 2)).toBeNull()
    expect(chaosKey('KeyA', true, 2)).toBeNull()
  })
})
