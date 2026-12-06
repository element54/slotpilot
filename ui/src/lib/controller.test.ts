import { describe, expect, it } from 'vitest'
import { connected, controllerNotice, simulated } from './controller'
import { translate } from './i18n'
import type { ControllerStatus } from './protocol'

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params)

const legacy: ControllerStatus = {
  kind: 'legacy',
  port: '/dev/ttyACM0',
  state: 'connected',
  error: null,
  detail: null,
}

describe('simulated', () => {
  it('is true for the simulator only', () => {
    expect(simulated(null)).toBe(true)
    expect(simulated({ ...legacy, kind: 'simulator', port: null })).toBe(true)
    expect(simulated(legacy)).toBe(false)
  })

  it('is false while a connector test runs', () => {
    expect(simulated({ ...legacy, kind: 'simulator', port: null, state: 'testing' })).toBe(false)
  })
})

describe('connected', () => {
  it('is true only while the controller is connected', () => {
    expect(connected(null)).toBe(true)
    expect(connected(legacy)).toBe(true)
    expect(connected({ ...legacy, state: 'connecting' })).toBe(false)
    expect(connected({ ...legacy, state: 'failed', error: 'lost' })).toBe(false)
    expect(connected({ ...legacy, state: 'testing' })).toBe(false)
  })
})

describe('controllerNotice', () => {
  it('says nothing while all is well', () => {
    expect(controllerNotice(null, t)).toBeNull()
    expect(controllerNotice({ ...legacy, kind: 'simulator', port: null }, t)).toBeNull()
    expect(controllerNotice(legacy, t)).toBeNull()
  })

  it('shows that a connector test runs', () => {
    expect(controllerNotice({ ...legacy, state: 'testing' }, t)).toEqual({
      alert: false,
      text: 'An administrator is testing a connector. The track is connected again when the test ends.',
      detail: null,
    })
  })

  it('shows that it connects', () => {
    expect(controllerNotice({ ...legacy, state: 'connecting' }, t)).toEqual({
      alert: false,
      text: 'Connecting to the legacy controller on /dev/ttyACM0 …',
      detail: null,
    })
  })

  it('shows why it failed, with the system’s own words', () => {
    const notice = controllerNotice(
      {
        ...legacy,
        state: 'failed',
        error: 'port',
        detail: 'cannot open the serial port: No such file or directory',
      },
      t,
    )
    expect(notice).toEqual({
      alert: true,
      text: 'Legacy controller on /dev/ttyACM0: the serial port cannot be opened. Trying again every few seconds.',
      detail: 'cannot open the serial port: No such file or directory',
    })
    expect(
      controllerNotice({ ...legacy, state: 'failed', error: 'lost' }, t)?.text,
    ).toBe('Legacy controller on /dev/ttyACM0: the connection broke. Trying again every few seconds.')
  })
})
