import { describe, expect, it } from 'vitest';
import {
  connected,
  controllerKindKey,
  controllerNotice,
  mainDevice,
  onControlUnit,
  simulated,
} from './controller';
import { translate } from './i18n';
import type { DeviceStatus } from './protocol';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const cockpitXp: DeviceStatus = {
  id: 'due',
  name: 'Due',
  kind: 'cockpitxp_arduino_due',
  main: true,
  on_failure: 'pause',
  port: '/dev/ttyACM0',
  box_number: null,
  address: null,
  uid: null,
  state: 'connected',
  error: null,
  detail: null,
  clock: 'main',
  timing_inputs: true,
  accuracy_ms: null,
  interruption: null,
  found_config: null,
  start_lights: [],
  control_unit: null,
};

describe('mainDevice', () => {
  it('is the main device of the list', () => {
    const relays: DeviceStatus = {
      ...cockpitXp,
      id: 'relays',
      name: 'Relays',
      main: false,
      state: 'connecting',
    };
    expect(mainDevice([relays, cockpitXp])).toBe(cockpitXp);
    expect(mainDevice([relays])).toBeNull();
    expect(mainDevice(undefined)).toBeNull();
  });
});

describe('simulated', () => {
  it('is true for the simulator only', () => {
    expect(simulated(null)).toBe(true);
    expect(simulated({ ...cockpitXp, kind: 'simulator', port: null })).toBe(true);
    expect(simulated(cockpitXp)).toBe(false);
  });

  it('is false while a connector test runs', () => {
    expect(simulated({ ...cockpitXp, kind: 'simulator', port: null, state: 'testing' })).toBe(
      false,
    );
  });
});

describe('connected', () => {
  it('is true only while the controller is connected', () => {
    expect(connected(null)).toBe(true);
    expect(connected(cockpitXp)).toBe(true);
    expect(connected({ ...cockpitXp, state: 'connecting' })).toBe(false);
    expect(connected({ ...cockpitXp, state: 'failed', error: 'lost' })).toBe(false);
    expect(connected({ ...cockpitXp, state: 'testing' })).toBe(false);
  });
});

describe('controllerNotice', () => {
  it('says nothing while all is well', () => {
    expect(controllerNotice(null, t)).toBeNull();
    expect(controllerNotice({ ...cockpitXp, kind: 'simulator', port: null }, t)).toBeNull();
    expect(controllerNotice(cockpitXp, t)).toBeNull();
    // A state this UI does not know (such as one dropped by the service).
    const retired = 'retired' as string as DeviceStatus['state'];
    expect(controllerNotice({ ...cockpitXp, main: false, state: retired }, t)).toBeNull();
  });

  it('shows that a connector test runs', () => {
    expect(controllerNotice({ ...cockpitXp, state: 'testing' }, t)).toEqual({
      alert: false,
      text: 'An administrator is testing a connector. The track is connected again when the test ends.',
      detail: null,
    });
  });

  it('shows that its firmware is updated, which is no failure', () => {
    const notice = controllerNotice({ ...cockpitXp, state: 'updating' }, t);
    expect(notice?.alert).toBe(false);
    expect(notice?.text).toContain('firmware update');
  });

  it('says that the connection is being made again and the run goes on', () => {
    const follow = { ...cockpitXp, interruption: { passes_follow: true } };
    const interrupted = 'Connection interrupted, reconnecting …';
    expect(controllerNotice(follow, t)).toEqual({ alert: false, text: interrupted, detail: null });
    expect(controllerNotice(follow, t, true)?.text).toBe(
      `${interrupted} The run goes on. Passes made meanwhile are added once the device is back.`,
    );
    // No promise for a device that does not keep them.
    const gone = { ...cockpitXp, interruption: { passes_follow: false } };
    expect(controllerNotice(gone, t, true)?.text).toBe(`${interrupted} The run goes on.`);
    // An update or a test of the device says so itself.
    expect(controllerNotice({ ...follow, state: 'updating' }, t, true)?.text).toBe(
      t('controller.updating'),
    );
  });

  it('shows that it connects', () => {
    expect(controllerNotice({ ...cockpitXp, state: 'connecting' }, t)).toEqual({
      alert: false,
      text: 'Connecting to Cockpit-XP Arduino Due at /dev/ttyACM0 …',
      detail: null,
    });
  });

  it('shows why it failed, with the system’s own words', () => {
    const notice = controllerNotice(
      {
        ...cockpitXp,
        state: 'failed',
        error: 'port',
        detail: 'cannot open the serial port: No such file or directory',
      },
      t,
    );
    expect(notice).toEqual({
      alert: true,
      text: 'Cockpit-XP Arduino Due at /dev/ttyACM0: the serial port cannot be opened. Trying again every few seconds.',
      detail: 'cannot open the serial port: No such file or directory',
    });
    expect(controllerNotice({ ...cockpitXp, state: 'failed', error: 'lost' }, t)?.text).toBe(
      'Cockpit-XP Arduino Due at /dev/ttyACM0: the connection broke. Trying again every few seconds.',
    );
  });

  it('leaves out where the device is when the status does not say', () => {
    const nowhere = { ...cockpitXp, port: null };
    expect(controllerNotice({ ...nowhere, state: 'connecting' }, t)?.text).toBe(
      'Connecting to Cockpit-XP Arduino Due …',
    );
    expect(controllerNotice({ ...nowhere, state: 'failed', error: 'wiring' }, t)?.text).toBe(
      `Cockpit-XP Arduino Due: ${t('controller.error.wiring')} Trying again every few seconds.`,
    );
  });

  it('says how to pair a device over Bluetooth that refuses', () => {
    const ble: DeviceStatus = { ...cockpitXp, kind: 'osrp_ble', port: null, uid: '7C1F' };
    expect(controllerNotice({ ...ble, state: 'connecting' }, t)?.text).toBe(
      'Looking for the OSRP device 7C1F over Bluetooth …',
    );
    const refused = controllerNotice({ ...ble, state: 'failed', error: 'not_paired' }, t);
    expect(refused?.alert).toBe(true);
    expect(refused?.text).toContain('OSRP device 7C1F: the device refuses the connection');
    expect(refused?.text).toContain('Bluetooth settings');
    expect(controllerNotice({ ...ble, state: 'failed', error: 'not_in_range' }, t)?.text).toContain(
      'must be paired in the operating system first',
    );
    expect(
      controllerNotice({ ...ble, state: 'failed', error: 'bluetooth_unavailable' }, t)?.text,
    ).toContain('Bluetooth is not available');
  });

  it('names a device on the network by its address or uid', () => {
    const network: DeviceStatus = { ...cockpitXp, kind: 'osrp_tcp', port: null };
    const at = { ...network, address: '192.168.1.20:7350' };
    expect(controllerNotice({ ...at, state: 'connecting' }, t)?.text).toBe(
      'Connecting to OSRP device (network) at 192.168.1.20:7350 …',
    );
    expect(controllerNotice({ ...at, state: 'failed', error: 'unreachable' }, t)?.text).toBe(
      'OSRP device (network) at 192.168.1.20:7350: the device cannot be reached at this address. Trying again every few seconds.',
    );
    const byUid = { ...network, uid: '7C1F' };
    expect(controllerNotice({ ...byUid, state: 'connecting' }, t)?.text).toBe(
      'Looking for the OSRP device 7C1F on the network …',
    );
    expect(controllerNotice({ ...byUid, state: 'failed', error: 'not_announced' }, t)?.text).toBe(
      'OSRP device 7C1F: no device with this uid announces itself on the network. Trying again every few seconds.',
    );
  });

  it('names the USB box by its box number', () => {
    const usbBox: DeviceStatus = {
      ...cockpitXp,
      kind: 'cockpitxp_usb_box',
      port: null,
      box_number: 2,
    };
    expect(controllerNotice({ ...usbBox, state: 'connecting' }, t)?.text).toBe(
      'Connecting to Cockpit-XP USB-Box 2 …',
    );
    expect(controllerNotice({ ...usbBox, state: 'failed', error: 'not_found' }, t)?.text).toBe(
      'Cockpit-XP USB-Box 2: no Cockpit-XP USB-Box with this box number is plugged in. Trying again every few seconds.',
    );
    const anyBox: DeviceStatus = { ...usbBox, box_number: null };
    expect(controllerNotice({ ...anyBox, state: 'connecting' }, t)?.text).toBe(
      'Connecting to the Cockpit-XP USB-Box …',
    );
    expect(controllerNotice({ ...anyBox, state: 'failed', error: 'several_boxes' }, t)?.text).toBe(
      'Cockpit-XP USB-Box: several Cockpit-XP USB-Boxes are plugged in; enter the box number in the track profile. Trying again every few seconds.',
    );
  });

  it('says what a device the service may not open needs, on a serial port or the USB box', () => {
    const usbBox: DeviceStatus = {
      ...cockpitXp,
      kind: 'cockpitxp_usb_box',
      port: null,
      box_number: 2,
    };
    const serial: DeviceStatus = { ...cockpitXp, kind: 'osrp_serial' };
    const access =
      'the service may not open the device. On Linux its user needs the group “dialout” for a serial port (“uucp” on Arch Linux), a udev rule for the Cockpit-XP USB-Box (see the handbook, page “Hardware”).';
    expect(controllerNotice({ ...usbBox, state: 'failed', error: 'access' }, t)?.text).toBe(
      `Cockpit-XP USB-Box 2: ${access} Trying again every few seconds.`,
    );
    expect(controllerNotice({ ...serial, state: 'failed', error: 'access' }, t)?.text).toBe(
      `${t('wiring.kind.osrp_serial')} at /dev/ttyACM0: ${access} Trying again every few seconds.`,
    );
    const de = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('de', key, params);
    expect(controllerNotice({ ...serial, state: 'failed', error: 'access' }, de)?.text).toContain(
      'Unter Linux braucht sein Benutzer für einen seriellen Anschluss die Gruppe „dialout“ („uucp“ unter Arch Linux), für die Cockpit-XP USB-Box eine udev-Regel (siehe Handbuch, Seite „Hardware“).',
    );
  });
});

describe('controllerKindKey', () => {
  it('names every kind of controller with its own text', () => {
    expect(controllerKindKey('simulator')).toBe('wiring.kind.simulator');
    expect(controllerKindKey('cockpitxp_arduino_due')).toBe('wiring.kind.cockpitxp_arduino_due');
    expect(controllerKindKey('cockpitxp_usb_box')).toBe('wiring.kind.cockpitxp_usb_box');
    expect(controllerKindKey('osrp_serial')).toBe('wiring.kind.osrp_serial');
    expect(controllerKindKey('osrp_tcp')).toBe('wiring.kind.osrp_tcp');
    expect(controllerKindKey('osrp_ble')).toBe('wiring.kind.osrp_ble');
  });
});

describe('onControlUnit', () => {
  it('tells a track whose main device is a Carrera Control Unit', () => {
    expect(onControlUnit(undefined)).toBe(false);
    expect(onControlUnit([{ main: true, kind: 'carrera_cu_ble' }])).toBe(true);
    expect(onControlUnit([{ main: true, kind: 'carrera_cu_serial' }])).toBe(true);
    expect(
      onControlUnit([
        { main: true, kind: 'cockpitxp_arduino_due' },
        { main: false, kind: 'adalight' },
      ]),
    ).toBe(false);
  });
});
