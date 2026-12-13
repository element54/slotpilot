import { describe, expect, it } from 'vitest';
import type { ControllerDevice, ControllerPage, FoundDevice } from './api';
import {
  PROFILE_ID,
  deviceRows,
  forget,
  linkOf,
  parseLink,
  parseRemembered,
  remember,
  rowName,
} from './osrpDevices';

const found = (link: string, fields: Partial<FoundDevice> = {}): FoundDevice => ({
  link,
  transport: link.startsWith('serial:') ? 'serial' : link.startsWith('tcp:') ? 'tcp' : 'ble',
  port: link.startsWith('serial:') ? link.slice(7) : null,
  usb: null,
  address: null,
  uid: null,
  name: null,
  board: null,
  firmware: null,
  proto: null,
  held: null,
  safe: null,
  profile: false,
  managed: false,
  profile_device: null,
  profile_name: null,
  ...fields,
});

const profilePage = (fields: Partial<ControllerPage> = {}): ControllerPage => ({
  kind: 'osrp_serial',
  device: {
    uid: 'F00D',
    name: 'Basement',
    board: 'esp32s3',
    firmware: '0.3.1',
    port: 'COM3',
    address: null,
  } as ControllerDevice,
  may_change: true,
  held_elsewhere: false,
  chosen: null,
  profile_device: 'main',
  profile_name: 'Main',
  ...fields,
});

describe('links', () => {
  it('names the track profile’s device by no link', () => {
    expect(linkOf(PROFILE_ID)).toBeNull();
    expect(linkOf('serial:COM7')).toBe('serial:COM7');
  });

  it('reads how a link reaches its device', () => {
    expect(parseLink('serial:/dev/ttyACM0')).toEqual({
      transport: 'serial',
      where: '/dev/ttyACM0',
    });
    expect(parseLink('tcp:[fe80::1]:7350')).toEqual({ transport: 'tcp', where: '[fe80::1]:7350' });
    expect(parseLink('ble:7C1F')).toEqual({ transport: 'ble', where: '7C1F' });
    expect(parseLink('usb:1')).toBeNull();
    expect(parseLink('serial:')).toBeNull();
    expect(parseLink('COM3')).toBeNull();
  });
});

describe('devices remembered', () => {
  it('reads what was stored, each link once, nothing unreadable', () => {
    expect(parseRemembered(null)).toEqual([]);
    expect(parseRemembered('{')).toEqual([]);
    expect(parseRemembered('{"a":1}')).toEqual([]);
    expect(parseRemembered('["serial:COM7", 3, "nonsense", "serial:COM7", "tcp:a:1"]')).toEqual([
      'serial:COM7',
      'tcp:a:1',
    ]);
  });

  it('adds a link once and takes it away', () => {
    expect(remember(['serial:COM7'], 'tcp:a:1')).toEqual(['serial:COM7', 'tcp:a:1']);
    expect(remember(['serial:COM7'], 'serial:COM7')).toEqual(['serial:COM7']);
    expect(forget(['serial:COM7', 'tcp:a:1'], 'serial:COM7')).toEqual(['tcp:a:1']);
  });
});

describe('deviceRows', () => {
  it('lists the track profile’s device first, then those found, then those remembered', () => {
    const rows = deviceRows(
      profilePage(),
      [
        found('tcp:7C1F', { uid: '7C1F', address: '192.0.2.7:7350', held: true }),
        found('serial:COM3', { profile: true, uid: 'F00D' }),
        found('serial:COM7', { uid: '5BA2', name: 'Spare' }),
      ],
      ['tcp:osc.local:9000', 'serial:COM7'],
    );
    expect(rows.map((row) => row.id)).toEqual([
      PROFILE_ID,
      'serial:COM7',
      'tcp:7C1F',
      'tcp:osc.local:9000',
    ]);
    const [own, spare, network, byHand] = rows;
    expect(own).toMatchObject({
      name: 'Basement',
      uid: 'F00D',
      transport: 'serial',
      where: 'COM3',
      held: true,
      profile: true,
    });
    expect(spare).toMatchObject({ name: 'Spare', where: 'COM7', manual: true, missing: false });
    expect(network).toMatchObject({ where: '192.0.2.7:7350', held: true, manual: false });
    expect(byHand).toMatchObject({
      transport: 'tcp',
      where: 'osc.local:9000',
      held: null,
      manual: true,
      missing: true,
    });
  });

  it('lists a serial port as not known to be an OSRP device until opened', () => {
    const pico = {
      vid: 0x2e8a,
      pid: 0x0009,
      manufacturer: 'Raspberry Pi',
      product: 'Pico 2',
      serial_number: null,
    };
    const rows = deviceRows(
      null,
      [
        found('serial:COM5', { usb: pico }),
        found('serial:COM7', { uid: '5BA2', usb: pico, managed: true, held: true }),
        found('tcp:7C1F', { transport: 'tcp', uid: '7C1F', name: 'Keller' }),
      ],
      [],
    );
    const row = (id: string) => rows.find((each) => each.id === id)!;
    const [port, managed, network] = ['serial:COM5', 'serial:COM7', 'tcp:7C1F'].map(row);
    expect(port).toMatchObject({ unopened: true, held: null, usb: pico, where: 'COM5' });
    expect(rowName(port)).toBe('COM5');
    expect(managed).toMatchObject({ unopened: false, held: true });
    expect(network).toMatchObject({ unopened: false, held: null, usb: null });
  });

  it('lists no track profile device for a controller that speaks no OSRP', () => {
    const rows = deviceRows(profilePage({ kind: 'simulator', device: null }), [], []);
    expect(rows).toEqual([]);
  });

  it('lists the track profile’s device while it is away or held elsewhere', () => {
    const [away] = deviceRows(profilePage({ kind: 'osrp_tcp', device: null }), [], []);
    expect(away).toMatchObject({ id: PROFILE_ID, transport: 'tcp', uid: null, held: null });
    const [held] = deviceRows(
      profilePage({ kind: 'osrp_ble', device: null, held_elsewhere: true }),
      [],
      [],
    );
    expect(held.held).toBe(true);
  });

  it('names a row by its name, else its uid, else where it is', () => {
    const [own, spare, byHand] = deviceRows(
      profilePage({ device: { ...profilePage().device!, name: '' } }),
      [found('serial:COM7', { uid: '5BA2' })],
      ['tcp:osc.local:9000'],
    );
    expect(rowName(own)).toBe('F00D');
    expect(rowName(spare)).toBe('5BA2');
    expect(rowName(byHand)).toBe('osc.local:9000');
  });
});
