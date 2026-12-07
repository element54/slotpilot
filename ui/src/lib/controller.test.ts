import { describe, expect, it } from 'vitest'
import { connected, controllerNotice, simulated } from './controller'
import { translate } from './i18n'
import type { ControllerStatus } from './protocol'

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params)

const legacy: ControllerStatus = {
  kind: 'legacy',
  port: '/dev/ttyACM0',
  box_number: null,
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

  it('names the USB box by its box number', () => {
    const usbBox: ControllerStatus = { ...legacy, kind: 'usb_box', port: null, box_number: 2 }
    expect(controllerNotice({ ...usbBox, state: 'connecting' }, t)?.text).toBe(
      'Connecting to USB box 2 …',
    )
    expect(controllerNotice({ ...usbBox, state: 'failed', error: 'not_found' }, t)?.text).toBe(
      'USB box 2: no USB box with this box number is plugged in. Trying again every few seconds.',
    )
    const anyBox: ControllerStatus = { ...usbBox, box_number: null }
    expect(controllerNotice({ ...anyBox, state: 'connecting' }, t)?.text).toBe(
      'Connecting to the USB box …',
    )
    expect(controllerNotice({ ...anyBox, state: 'failed', error: 'several_boxes' }, t)?.text).toBe(
      'USB box: several USB boxes are plugged in; enter the box number in the track profile. Trying again every few seconds.',
    )
    expect(controllerNotice({ ...usbBox, state: 'failed', error: 'access' }, t)?.text).toBe(
      'USB box 2: the service may not open the device; on Linux it needs a udev rule (see the README). Trying again every few seconds.',
    )
  })
})
