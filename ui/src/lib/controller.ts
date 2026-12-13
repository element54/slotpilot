// The track controller in race control: whether the simulator is it, and
// what to show while the connection to a real one is not up. The service
// lists every device of the track profile; until the pages show each
// device, they show the main device as the controller.

import type { DeviceDiagnostics, TrackDiagnostics } from './api';
import type { MessageKey, Translate } from './i18n';
import type { DeviceStatus } from './protocol';

type ControllerStatus = DeviceStatus;

/** The main device of the track profile, whose clock times the race;
 * `null` before the service said. */
export function mainDevice(devices: DeviceStatus[] | undefined): DeviceStatus | null {
  return devices?.find((device) => device.main) ?? null;
}

/** The main device as the page for testing the track profile shows it. */
export function mainDiagnostics(diagnostics: TrackDiagnostics): DeviceDiagnostics | null {
  return diagnostics.devices.find((entry) => entry.device.main) ?? null;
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
    case 'legacy_arduino_due':
      return 'wiring.kind.legacy_arduino_due';
    case 'legacy_usb_box':
      return 'wiring.kind.legacy_usb_box';
    case 'osrp_serial':
      return 'wiring.kind.osrp_serial';
    case 'osrp_tcp':
      return 'wiring.kind.osrp_tcp';
    case 'osrp_ble':
      return 'wiring.kind.osrp_ble';
  }
}

interface ControllerNotice {
  /** A failure, rather than connecting. */
  alert: boolean;
  text: string;
  /** The system's own words about the failure, for finding the cause. */
  detail: string | null;
}

/** What race control is told while the controller is not connected;
 * `null` when it is. */
export function controllerNotice(
  controller: ControllerStatus | null,
  t: Translate,
): ControllerNotice | null {
  // The main device is never inactive; an inactive one has nothing to say.
  if (controller === null || controller.state === 'connected' || controller.state === 'inactive')
    return null;
  const device = t(controllerKindKey(controller.kind));
  const place = controller.port ?? controller.address ?? '';
  const box = controller.box_number;
  const uid = controller.uid;
  if (controller.state === 'testing') {
    return { alert: false, text: t('controller.testing'), detail: null };
  }
  if (controller.state === 'connecting') {
    return {
      alert: false,
      text:
        controller.kind === 'legacy_usb_box'
          ? box === null
            ? t('controller.connecting_box_any')
            : t('controller.connecting_box', { box })
          : uid !== null
            ? controller.kind === 'osrp_ble'
              ? t('controller.connecting_ble', { uid })
              : t('controller.connecting_uid', { uid })
            : t('controller.connecting', { device, place }),
      detail: null,
    };
  }
  const reason = t(`controller.error.${controller.error ?? 'io'}`);
  return {
    alert: true,
    text:
      controller.kind === 'legacy_usb_box'
        ? box === null
          ? t('controller.failed_box_any', { reason })
          : t('controller.failed_box', { box, reason })
        : uid !== null
          ? t('controller.failed_uid', { uid, reason })
          : t('controller.failed', { device, place, reason }),
    detail: controller.detail,
  };
}
