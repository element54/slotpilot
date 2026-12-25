// The devices of the track profile in race control and the tests: the
// main device, whose connection decides whether a run may start and
// whether the simulator plays the track, and what to show while a
// device's connection is not up.

import { interrupted } from './deviceStatus';
import type { MessageKey, Translate } from './i18n';
import type { DeviceStatus } from './protocol';

type ControllerStatus = DeviceStatus;

/** The main device of the track profile, whose clock times the race;
 * `null` before the service said. */
export function mainDevice(devices: DeviceStatus[] | undefined): DeviceStatus | null {
  return devices?.find((device) => device.main) ?? null;
}

/** Whether the chosen track's main device is a Carrera Control Unit, which
 * runs its own start lights at every start and resume and switches no
 * single lane's power: start modes, pursuit and Le Mans starts and lanes
 * off at the finish have no effect there. */
export function onControlUnit(
  devices: readonly Pick<DeviceStatus, 'main' | 'kind'>[] | undefined,
): boolean {
  return (devices ?? []).some(
    (device) =>
      device.main && (device.kind === 'carrera_cu_serial' || device.kind === 'carrera_cu_ble'),
  );
}

/** Whether the simulator is the controller, so simulated passes and chaos
 * buttons work. */
export function simulated(controller: ControllerStatus | null): boolean {
  return controller === null || (controller.kind === 'simulator' && controller.state !== 'testing');
}

/** Whether the controller is connected, so what race control shows about
 * the track (e.g. the track power) is true. */
export function connected(controller: ControllerStatus | null): boolean {
  return controller === null || controller.state === 'connected';
}

/** The text naming a kind of controller, e.g. in the wiring and connector
 * tests. */
export function controllerKindKey(kind: ControllerStatus['kind']): MessageKey {
  switch (kind) {
    case 'simulator':
      return 'wiring.kind.simulator';
    case 'cockpitxp_arduino_due':
      return 'wiring.kind.cockpitxp_arduino_due';
    case 'cockpitxp_usb_box':
      return 'wiring.kind.cockpitxp_usb_box';
    case 'osrp_serial':
      return 'wiring.kind.osrp_serial';
    case 'osrp_tcp':
      return 'wiring.kind.osrp_tcp';
    case 'osrp_ble':
      return 'wiring.kind.osrp_ble';
    case 'rpi_gpio':
      return 'wiring.kind.rpi_gpio';
    case 'adalight':
      return 'wiring.kind.adalight';
    case 'carrera_cu_serial':
      return 'wiring.kind.carrera_cu_serial';
    case 'carrera_cu_ble':
      return 'wiring.kind.carrera_cu_ble';
    case 'bepfe':
      return 'wiring.kind.bepfe';
  }
}

interface ControllerNotice {
  /** A failure, rather than connecting. */
  alert: boolean;
  text: string;
  /** The system's own words about the failure, for finding the cause. */
  detail: string | null;
}

/** What race control is told while the controller is not connected, or its
 * connection is interrupted and being made again, which a run (`running`)
 * goes on through; `null` when all is well. */
export function controllerNotice(
  controller: ControllerStatus | null,
  t: Translate,
  running = false,
): ControllerNotice | null {
  if (controller !== null && interrupted(controller)) {
    const text = [t('controller.interrupted')];
    if (running) text.push(t('controller.interrupted_run'));
    if (running && controller.interruption?.passes_follow) {
      text.push(t('controller.interrupted_passes'));
    }
    return { alert: false, text: text.join(' '), detail: null };
  }
  // Connected, or in a state this UI does not know: nothing to say.
  if (
    controller === null ||
    (controller.state !== 'connecting' &&
      controller.state !== 'testing' &&
      controller.state !== 'updating' &&
      controller.state !== 'failed')
  )
    return null;
  const device = t(controllerKindKey(controller.kind));
  // None after e.g. a wiring failure, which comes before a port is opened.
  const place = controller.port ?? controller.address ?? null;
  const box = controller.box_number;
  const uid = controller.uid;
  if (controller.state === 'testing') {
    return { alert: false, text: t('controller.testing'), detail: null };
  }
  if (controller.state === 'updating') {
    return { alert: false, text: t('controller.updating'), detail: null };
  }
  if (controller.state === 'connecting') {
    return {
      alert: false,
      text:
        controller.kind === 'cockpitxp_usb_box'
          ? box === null
            ? t('controller.connecting_box_any')
            : t('controller.connecting_box', { box })
          : uid !== null
            ? controller.kind === 'osrp_ble'
              ? t('controller.connecting_ble', { uid })
              : t('controller.connecting_uid', { uid })
            : place === null
              ? t('controller.connecting_kind', { device })
              : t('controller.connecting', { device, place }),
      detail: null,
    };
  }
  const reason = t(`controller.error.${controller.error ?? 'io'}`);
  return {
    alert: true,
    text:
      controller.kind === 'cockpitxp_usb_box'
        ? box === null
          ? t('controller.failed_box_any', { reason })
          : t('controller.failed_box', { box, reason })
        : uid !== null
          ? t('controller.failed_uid', { uid, reason })
          : place === null
            ? t('controller.failed_kind', { device, reason })
            : t('controller.failed', { device, place, reason }),
    detail: controller.detail,
  };
}
