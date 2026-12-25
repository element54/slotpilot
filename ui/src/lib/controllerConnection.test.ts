import { describe, expect, it } from 'vitest';
import {
  type ConnectionForm,
  connectionKinds,
  connectionValid,
  controllerFile,
  currentConnection,
  deviceLink,
  hasPort,
  isCarreraCu,
  makerKey,
  offeredKinds,
  osrpKinds,
  testKinds,
  untriedKey,
  validBoxNumber,
} from './controllerConnection';
import { translate } from './i18n';

const form = (fields: Partial<ConnectionForm>): ConnectionForm => ({
  kind: 'osrp_serial',
  port: '',
  boxNumber: null,
  tcpBy: 'uid',
  host: '',
  tcpPort: null,
  uid: '',
  address: '',
  bepfeRelays: 'standard',
  bepfeLight: null,
  ...fields,
});

describe('controllerConnection', () => {
  it('reads the kinds of before Cockpit-XP as the new ones', () => {
    expect(currentConnection({ kind: 'legacy_arduino_due', port: 'COM3' })).toEqual({
      kind: 'cockpitxp_arduino_due',
      port: 'COM3',
    });
    expect(currentConnection({ kind: 'legacy_usb_box' })).toEqual({ kind: 'cockpitxp_usb_box' });
    expect(currentConnection({ kind: 'legacy_usb_box', box_number: 2 })).toEqual({
      kind: 'cockpitxp_usb_box',
      box_number: 2,
    });
    const osrp = { kind: 'osrp_ble', uid: '7C1F' } as const;
    expect(currentConnection(osrp)).toEqual(osrp);
  });

  it('names the controller as a track profile does', () => {
    expect(controllerFile(form({ kind: 'osrp_serial', port: ' COM3 ' }))).toEqual({
      kind: 'osrp_serial',
      port: 'COM3',
    });
    expect(controllerFile(form({ kind: 'osrp_ble', uid: ' 7c1f ' }))).toEqual({
      kind: 'osrp_ble',
      uid: '7C1F',
    });
    expect(
      controllerFile(form({ kind: 'osrp_tcp', tcpBy: 'address', host: 'a', tcpPort: 7351 })),
    ).toEqual({ kind: 'osrp_tcp', host: 'a', port: 7351 });
    expect(controllerFile(form({ kind: 'cockpitxp_usb_box' }))).toEqual({
      kind: 'cockpitxp_usb_box',
    });
    expect(controllerFile(form({ kind: 'cockpitxp_usb_box', boxNumber: 2 }))).toEqual({
      kind: 'cockpitxp_usb_box',
      box_number: 2,
    });
    expect(controllerFile(form({ kind: 'simulator' }))).toEqual({ kind: 'simulator' });
  });

  it('offers the OSRP kinds apart', () => {
    expect(osrpKinds).toEqual(['osrp_serial', 'osrp_tcp', 'osrp_ble']);
  });

  it("offers the Raspberry Pi's pins only on one, or if chosen already", () => {
    expect(offeredKinds(true, null)).toEqual(connectionKinds);
    expect(offeredKinds(false, 'simulator')).not.toContain('rpi_gpio');
    expect(offeredKinds(false, 'rpi_gpio')).toEqual(connectionKinds);
  });

  it('offers the Control Unit on its cable and over Bluetooth LE', () => {
    expect(connectionKinds).toContain('carrera_cu_serial');
    expect(connectionKinds).toContain('carrera_cu_ble');
    expect(isCarreraCu('carrera_cu_ble')).toBe(true);
    expect(isCarreraCu('osrp_ble')).toBe(false);
    expect(controllerFile(form({ kind: 'carrera_cu_serial', port: ' COM4 ' }))).toEqual({
      kind: 'carrera_cu_serial',
      port: 'COM4',
    });
    expect(controllerFile(form({ kind: 'carrera_cu_ble' }))).toEqual({ kind: 'carrera_cu_ble' });
    // The address is kept, else the first one found is taken.
    expect(
      controllerFile(form({ kind: 'carrera_cu_ble', address: ' C0:FF:EE:00:00:01 ' })),
    ).toEqual({ kind: 'carrera_cu_ble', address: 'C0:FF:EE:00:00:01' });
    expect(hasPort('carrera_cu_serial')).toBe(true);
    expect(connectionValid(form({ kind: 'carrera_cu_serial' }))).toBe(false);
    expect(connectionValid(form({ kind: 'carrera_cu_ble' }))).toBe(true);
    expect(connectionValid(form({ kind: 'carrera_cu_ble', address: 'C0 FF' }))).toBe(false);
  });

  it('says which kinds were not tried on a real device or track yet', () => {
    expect(untriedKey('carrera_cu_serial')).toBe('profiles.carrera_cu.untried');
    expect(untriedKey('carrera_cu_ble')).toBe('profiles.carrera_cu.untried');
    expect(untriedKey('cockpitxp_arduino_due')).toBe('profiles.cockpitxp_arduino_due.untried');
    expect(connectionKinds.filter((kind) => untriedKey(kind) !== null)).toEqual([
      'cockpitxp_arduino_due',
      'carrera_cu_serial',
      'carrera_cu_ble',
      'bepfe',
    ]);
  });

  it('knows whose devices need the notice that SlotPilot is independent', () => {
    expect(connectionKinds.filter((kind) => makerKey(kind) !== null)).toEqual([
      'cockpitxp_arduino_due',
      'cockpitxp_usb_box',
      'carrera_cu_serial',
      'carrera_cu_ble',
      'bepfe',
    ]);
    const notice = (language: 'en' | 'de', kind: ConnectionForm['kind']) =>
      translate(language, 'profiles.independent', { maker: translate(language, makerKey(kind)!) });
    expect(notice('en', 'cockpitxp_usb_box')).toBe(
      'SlotPilot is an independent project, not affiliated with or endorsed by the makers of Cockpit-XP.',
    );
    expect(notice('en', 'carrera_cu_ble')).toBe(
      'SlotPilot is an independent project, not affiliated with or endorsed by Carrera.',
    );
    expect(notice('de', 'cockpitxp_arduino_due')).toBe(
      'SlotPilot ist ein unabhängiges Projekt und steht in keiner Verbindung zu den Machern von Cockpit-XP.',
    );
    expect(notice('de', 'carrera_cu_serial')).toBe(
      'SlotPilot ist ein unabhängiges Projekt und steht in keiner Verbindung zu Carrera.',
    );
  });

  it('names a Bepfe-Impulselektronik with its relays and start light', () => {
    const box = form({ kind: 'bepfe', port: ' COM3 ' });
    expect(connectionKinds).toContain('bepfe');
    expect(testKinds).toContain('bepfe');
    expect(connectionValid(form({ kind: 'bepfe' }))).toBe(false);
    expect(controllerFile(box)).toEqual({ kind: 'bepfe', port: 'COM3' });
    expect(controllerFile({ ...box, bepfeRelays: 'classic', bepfeLight: 'five_reds' })).toEqual({
      kind: 'bepfe',
      port: 'COM3',
      relays: 'classic',
      start_light: 'five_reds',
    });
    expect(untriedKey('bepfe')).toBe('profiles.bepfe.untried');
  });

  it('knows which kinds are found by their port', () => {
    expect(hasPort('cockpitxp_arduino_due')).toBe(true);
    expect(hasPort('osrp_serial')).toBe(true);
    expect(hasPort('osrp_tcp')).toBe(false);
    expect(hasPort('cockpitxp_usb_box')).toBe(false);
  });

  it('takes box numbers 1 to 255 or none', () => {
    expect(validBoxNumber(null)).toBe(true);
    expect(validBoxNumber(1)).toBe(true);
    expect(validBoxNumber(255)).toBe(true);
    expect(validBoxNumber(0)).toBe(false);
    expect(validBoxNumber(256)).toBe(false);
    expect(validBoxNumber(1.5)).toBe(false);
  });

  it('checks only the fields of the kind chosen', () => {
    expect(connectionValid(form({ kind: 'simulator' }))).toBe(true);
    expect(connectionValid(form({ kind: 'osrp_serial' }))).toBe(false);
    expect(connectionValid(form({ kind: 'osrp_serial', port: ' COM3 ' }))).toBe(true);
    expect(connectionValid(form({ kind: 'cockpitxp_arduino_due', port: '/dev/ttyACM0' }))).toBe(
      true,
    );
    expect(connectionValid(form({ kind: 'cockpitxp_usb_box', boxNumber: 300 }))).toBe(false);
    expect(connectionValid(form({ kind: 'osrp_ble', uid: '7c1f' }))).toBe(true);
    expect(connectionValid(form({ kind: 'osrp_ble', uid: 'xyz' }))).toBe(false);
    expect(connectionValid(form({ kind: 'osrp_tcp', tcpBy: 'address', host: 'osc.local' }))).toBe(
      true,
    );
    expect(
      connectionValid(form({ kind: 'osrp_tcp', tcpBy: 'address', host: 'a', tcpPort: 0 })),
    ).toBe(false);
  });

  it('names an OSRP device as the service does', () => {
    expect(deviceLink(form({ port: ' COM3 ' }))).toBe('serial:COM3');
    expect(deviceLink(form({ kind: 'osrp_ble', uid: '7c1f' }))).toBe('ble:7C1F');
    expect(deviceLink(form({ kind: 'osrp_tcp', uid: '7c1f' }))).toBe('tcp:7C1F');
    expect(deviceLink(form({ kind: 'osrp_tcp', tcpBy: 'address', host: ' 192.168.1.20 ' }))).toBe(
      'tcp:192.168.1.20:7350',
    );
    expect(
      deviceLink(form({ kind: 'osrp_tcp', tcpBy: 'address', host: 'osc.local', tcpPort: 9000 })),
    ).toBe('tcp:osc.local:9000');
    expect(deviceLink(form({ kind: 'osrp_tcp', tcpBy: 'address', host: 'fe80::1' }))).toBe(
      'tcp:[fe80::1]:7350',
    );
    expect(deviceLink(form({ kind: 'osrp_tcp', tcpBy: 'address', host: '[fe80::1]' }))).toBe(
      'tcp:[fe80::1]:7350',
    );
  });

  it('names no device for other kinds or fields that name none', () => {
    expect(deviceLink(form({ kind: 'cockpitxp_arduino_due', port: 'COM3' }))).toBeNull();
    expect(deviceLink(form({ kind: 'simulator' }))).toBeNull();
    expect(deviceLink(form({ port: '' }))).toBeNull();
  });
});
