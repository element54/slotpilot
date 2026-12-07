// The track controller in race control: whether the simulator is it, and
// what to show while the connection to a real one is not up.

import type { MessageKey, Params } from './i18n'
import type { ControllerStatus } from './protocol'

type Translate = (key: MessageKey, params?: Params) => string

/** Whether the simulator is the controller, so simulated passes and chaos
 * buttons work. */
export function simulated(controller: ControllerStatus | null): boolean {
  return controller === null || (controller.kind === 'simulator' && controller.state !== 'testing')
}

/** Whether the controller is connected, so what race control shows about
 * the track (e.g. the track power) is true. */
export function connected(controller: ControllerStatus | null): boolean {
  return controller === null || controller.state === 'connected'
}

export interface ControllerNotice {
  /** A failure, rather than connecting. */
  alert: boolean
  text: string
  /** The system's own words about the failure, for finding the cause. */
  detail: string | null
}

/** What race control is told while the controller is not connected;
 * `null` when it is. */
export function controllerNotice(
  controller: ControllerStatus | null,
  t: Translate,
): ControllerNotice | null {
  if (controller === null || controller.state === 'connected') return null
  const port = controller.port ?? ''
  const box = controller.box_number
  const usbBox = controller.kind === 'usb_box'
  if (controller.state === 'testing') {
    return { alert: false, text: t('controller.testing'), detail: null }
  }
  if (controller.state === 'connecting') {
    return {
      alert: false,
      text: !usbBox
        ? t('controller.connecting', { port })
        : box === null
          ? t('controller.connecting_box_any')
          : t('controller.connecting_box', { box }),
      detail: null,
    }
  }
  const reason = t(`controller.error.${controller.error ?? 'io'}`)
  return {
    alert: true,
    text: !usbBox
      ? t('controller.failed', { port, reason })
      : box === null
        ? t('controller.failed_box_any', { reason })
        : t('controller.failed_box', { box, reason }),
    detail: controller.detail,
  }
}
