import { describe, expect, it } from 'vitest';
import type { BleDevice, OsrpDevice } from './api';
import { bleUidOptions, hostPort, tcpHostOptions, tcpUidOptions } from './osrpChoice';

function device(fields: Partial<OsrpDevice> & { uid: string }): OsrpDevice {
  return {
    addresses: [],
    board: null,
    firmware: null,
    host: `osrp-${fields.uid.toLowerCase()}.local`,
    name: null,
    port: 7350,
    proto: null,
    ...fields,
  };
}

function ble(fields: Partial<BleDevice>): BleDevice {
  return {
    board: null,
    detail: null,
    firmware: null,
    name: null,
    reached: 'answered',
    uid: null,
    ...fields,
  };
}

const keller = device({
  uid: '7C1F0A93',
  name: 'Keller',
  board: 'esp32-c3',
  firmware: '1.2.0',
  addresses: ['192.168.1.20', 'fe80::1'],
});
const bare = device({ uid: 'AB12', port: 7400 });

describe('tcpUidOptions', () => {
  it('shows name, uid and board, with where the device is below', () => {
    expect(tcpUidOptions([keller, bare], '')).toEqual([
      {
        value: '7C1F0A93',
        text: 'Keller · 7C1F0A93 · esp32-c3',
        detail: '192.168.1.20:7350 · 1.2.0',
      },
      { value: 'AB12', text: 'AB12', detail: 'osrp-ab12.local:7400' },
    ]);
  });

  it('narrows to what was typed, in any case', () => {
    expect(tcpUidOptions([keller, bare], 'ab').map((o) => o.value)).toEqual(['AB12']);
    expect(tcpUidOptions([keller, bare], 'keller').map((o) => o.value)).toEqual(['7C1F0A93']);
    expect(tcpUidOptions([keller, bare], '192.168').map((o) => o.value)).toEqual(['7C1F0A93']);
  });

  it('lists a uid once', () => {
    expect(tcpUidOptions([keller, { ...keller, name: 'Copy' }], '')).toHaveLength(1);
  });
});

describe('tcpHostOptions', () => {
  it('offers each host name and address, naming the device below', () => {
    expect(tcpHostOptions([keller, bare], '')).toEqual([
      { value: 'osrp-7c1f0a93.local', text: 'osrp-7c1f0a93.local', detail: 'Keller · 7C1F0A93' },
      { value: '192.168.1.20', text: '192.168.1.20', detail: 'Keller · 7C1F0A93' },
      { value: 'fe80::1', text: 'fe80::1', detail: 'Keller · 7C1F0A93' },
      { value: 'osrp-ab12.local', text: 'osrp-ab12.local', detail: 'AB12 · port 7400' },
    ]);
  });

  it('lists an address once and narrows to what was typed', () => {
    const twin = device({ uid: 'CD34', addresses: ['192.168.1.20'] });
    expect(tcpHostOptions([keller, twin], '192').map((o) => o.value)).toEqual(['192.168.1.20']);
    expect(tcpHostOptions([keller, bare], 'ab12').map((o) => o.value)).toEqual(['osrp-ab12.local']);
  });
});

describe('hostPort', () => {
  it('gives the port of the device at a host, null for the usual one', () => {
    expect(hostPort([keller, bare], 'osrp-ab12.local')).toBe(7400);
    expect(hostPort([keller, bare], '192.168.1.20')).toBeNull();
    expect(hostPort([keller, bare], 'elsewhere')).toBeNull();
  });
});

describe('bleUidOptions', () => {
  const reached = (how: BleDevice['reached']) => `<${how}>`;

  it('offers the devices with a uid, how they were reached below', () => {
    const devices = [
      ble({ uid: 'AA01', name: 'Bahn', board: 'nrf52', firmware: '0.9', reached: 'advertised' }),
      ble({ uid: null, name: 'Fremd', reached: 'not_paired' }),
      ble({ uid: 'BB02', detail: 'slow' }),
    ];
    expect(bleUidOptions(devices, '', reached)).toEqual([
      { value: 'AA01', text: 'Bahn · AA01 · nrf52', detail: '<advertised> · 0.9' },
      { value: 'BB02', text: 'BB02', detail: '<answered> · slow' },
    ]);
  });

  it('narrows to what was typed and lists a uid once', () => {
    const devices = [
      ble({ uid: 'AA01', name: 'Bahn' }),
      ble({ uid: 'AA01' }),
      ble({ uid: 'BB02' }),
    ];
    expect(bleUidOptions(devices, 'bahn', reached).map((o) => o.value)).toEqual(['AA01']);
    expect(bleUidOptions(devices, '', reached)).toHaveLength(2);
  });
});
