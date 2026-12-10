import { describe, expect, it } from 'vitest';
import type { OsrpDevice } from './api';
import {
  deviceAddress,
  deviceName,
  sortDevices,
  tcpTarget,
  tcpTargetValid,
  validUid,
  type TcpTargetForm,
} from './osrp';

const device: OsrpDevice = {
  uid: '7C1F0A93D2E4',
  name: null,
  board: 'esp32-s3',
  firmware: '0.1.0',
  proto: '1.0',
  host: 'osrp-7c1f0a93d2e4.local',
  port: 7350,
  addresses: ['192.168.1.20'],
};

describe('OSRP devices on the network', () => {
  it('names a device by its name, else its uid', () => {
    expect(deviceName(device)).toBe('OSRP 7C1F0A93D2E4');
    expect(deviceName({ ...device, name: 'Basement' })).toBe('Basement');
  });

  it('says where a device is', () => {
    expect(deviceAddress(device)).toBe('192.168.1.20:7350');
    expect(deviceAddress({ ...device, addresses: ['fd00::7'] })).toBe('[fd00::7]:7350');
    expect(deviceAddress({ ...device, addresses: [] })).toBe('osrp-7c1f0a93d2e4.local:7350');
  });

  it('lists devices by name, then uid', () => {
    const b = { ...device, uid: 'B', name: 'Basement' };
    const a = { ...device, uid: 'A', name: 'Attic' };
    expect(sortDevices([b, device, a]).map((d) => d.uid)).toEqual(['A', 'B', '7C1F0A93D2E4']);
  });

  it('checks and sends a uid or an address', () => {
    const form: TcpTargetForm = { tcpBy: 'uid', host: '', tcpPort: null, uid: ' 7c1f ' };
    expect(tcpTargetValid(form)).toBe(true);
    expect(tcpTarget(form)).toEqual({ uid: '7C1F' });
    expect(validUid('xyz')).toBe(false);
    expect(validUid('')).toBe(false);
    expect(validUid('0'.repeat(33))).toBe(false);

    const at: TcpTargetForm = { tcpBy: 'address', host: ' osc.local ', tcpPort: null, uid: '' };
    expect(tcpTarget(at)).toEqual({ host: 'osc.local' });
    expect(tcpTarget({ ...at, tcpPort: 7350 })).toEqual({ host: 'osc.local' });
    expect(tcpTarget({ ...at, tcpPort: 9000 })).toEqual({ host: 'osc.local', port: 9000 });
    expect(tcpTargetValid({ ...at, host: 'a b' })).toBe(false);
    expect(tcpTargetValid({ ...at, tcpPort: 0 })).toBe(false);
    expect(tcpTargetValid({ ...at, tcpPort: 65536 })).toBe(false);
  });
});
