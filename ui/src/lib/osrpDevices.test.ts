import { describe, expect, it } from 'vitest';
import type { FoundDevice } from './api';
import {
  PROFILE_ID,
  deviceRows,
  forget,
  isProfileId,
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
  profile: false,
  managed: false,
  updating: false,
  profile_device: null,
  profile_name: null,
  ...fields,
});

/** The track profile's device `id`, as the list names it. */
const profileDevice = (id: string, fields: Partial<FoundDevice> = {}): FoundDevice =>
  found(`profile:${id}`, {
    transport: 'serial',
    profile: true,
    profile_device: id,
    profile_name: id === 'main' ? 'Start' : 'Pit lane',
    ...fields,
  });

describe('links', () => {
  it('names the track profile’s main device by no link, every other by its link', () => {
    expect(linkOf(PROFILE_ID)).toBeNull();
    expect(linkOf('profile:pit')).toBe('profile:pit');
    expect(linkOf('serial:COM7')).toBe('serial:COM7');
  });

  it('tells the track profile’s devices from those found', () => {
    expect(isProfileId(PROFILE_ID)).toBe(true);
    expect(isProfileId('profile:pit')).toBe(true);
    expect(isProfileId('serial:COM7')).toBe(false);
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
  it('lists the track profile’s devices first, then those found, then those remembered', () => {
    const rows = deviceRows(
      [
        profileDevice('main', { uid: 'F00D', name: 'Basement', port: 'COM3' }),
        profileDevice('pit', { uid: 'B0A7', port: 'COM4' }),
        found('tcp:7C1F', { uid: '7C1F', address: '192.0.2.7:7350' }),
        found('serial:COM3', { profile: true, profile_device: 'main', uid: 'F00D' }),
        found('serial:COM7', { uid: '5BA2', name: 'Spare' }),
      ],
      ['tcp:osc.local:9000', 'serial:COM7', 'serial:COM3'],
    );
    expect(rows.map((row) => row.id)).toEqual([
      'profile:main',
      'profile:pit',
      'serial:COM7',
      'tcp:7C1F',
      'tcp:osc.local:9000',
    ]);
    const [own, pit, spare, network, byHand] = rows;
    expect(own).toMatchObject({
      name: 'Basement',
      uid: 'F00D',
      transport: 'serial',
      where: 'COM3',
      profile: true,
      profileName: 'Start',
    });
    expect(pit).toMatchObject({
      uid: 'B0A7',
      where: 'COM4',
      profile: true,
      profileName: 'Pit lane',
    });
    expect(spare).toMatchObject({ name: 'Spare', where: 'COM7', manual: true, missing: false });
    expect(spare.profileName).toBeNull();
    expect(network).toMatchObject({ where: '192.0.2.7:7350', manual: false });
    expect(byHand).toMatchObject({
      transport: 'tcp',
      where: 'osc.local:9000',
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
      [
        found('serial:COM5', { usb: pico }),
        found('serial:COM7', { uid: '5BA2', usb: pico, managed: true }),
        found('tcp:7C1F', { transport: 'tcp', uid: '7C1F', name: 'Keller' }),
      ],
      [],
    );
    const row = (id: string) => rows.find((each) => each.id === id)!;
    const [port, managed, network] = ['serial:COM5', 'serial:COM7', 'tcp:7C1F'].map(row);
    expect(port).toMatchObject({ unopened: true, usb: pico, where: 'COM5' });
    expect(rowName(port)).toBe('COM5');
    expect(managed).toMatchObject({ unopened: false });
    expect(network).toMatchObject({ unopened: false, usb: null });
  });

  it('lists a track profile device while it is away, never as an unopened port', () => {
    const [away] = deviceRows([profileDevice('pit', { transport: 'tcp', port: null })], []);
    expect(away).toMatchObject({
      id: 'profile:pit',
      transport: 'tcp',
      uid: null,
      unopened: false,
    });
    const [serial] = deviceRows([profileDevice('pit', { port: 'COM4' })], []);
    expect(serial.unopened).toBe(false);
  });

  it('names a row by its name, uid, name in the track profile, else where it is', () => {
    const [own, away, spare, byHand] = deviceRows(
      [
        profileDevice('main', { uid: 'F00D', name: null }),
        profileDevice('pit', { port: 'COM4' }),
        found('serial:COM7', { uid: '5BA2' }),
      ],
      ['tcp:osc.local:9000'],
    );
    expect(rowName(own)).toBe('F00D');
    expect(rowName(away)).toBe('Pit lane');
    expect(rowName(spare)).toBe('5BA2');
    expect(rowName(byHand)).toBe('osc.local:9000');
  });
});

describe('a device whose firmware is updated', () => {
  it('says so, not that it was never opened', () => {
    const [row] = deviceRows([found('serial:COM7', { updating: true })], []);
    expect(row.updating).toBe(true);
    expect(row.unopened).toBe(false);
  });
});
