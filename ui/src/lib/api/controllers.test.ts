import { describe, expect, it } from 'vitest';
import { withDevice } from './controllers';
import { fakeApi, json } from './testApi';

describe('Api', () => {
  it('asks for the pins a device named when last seen', async () => {
    const known = { device_id: 'F00D', pins: [], seen_at_s: 1 };
    const { api, calls } = fakeApi(() => json(200, known));
    expect(await api.knownPins({ track: 'club 1' })).toEqual(known);
    await api.knownPins({ device: 'F00D' });
    await api.knownPins({ port: '/dev/ttyACM0' });
    expect(calls.map((call) => call.url)).toEqual([
      '/api/diagnostics/pins?track=club+1',
      '/api/diagnostics/pins?device=F00D',
      '/api/diagnostics/pins?port=%2Fdev%2FttyACM0',
    ]);
  });

  it('asks a device for its pins by its connection', async () => {
    const pins = { device_id: 'F00D', pins: [], seen_at_s: 1, firmware: '1.0' };
    const { api, calls } = fakeApi(() => json(200, pins));
    const connection = { kind: 'osrp_serial', port: 'COM3' } as const;
    expect(await api.readPins(connection)).toEqual(pins);
    expect(calls[0].url).toBe('/api/diagnostics/pins');
    expect(calls[0].init?.method).toBe('POST');
    expect(JSON.parse(String(calls[0].init?.body))).toEqual({ connection });
  });
});

describe('withDevice', () => {
  it('names a found device by its link, the track profile device by nothing', () => {
    expect(withDevice('/api/controller', null)).toBe('/api/controller');
    expect(withDevice('/api/controller/key', 'serial:/dev/ttyACM0')).toBe(
      '/api/controller/key?device=serial%3A%2Fdev%2FttyACM0',
    );
  });

  it('adds further query parameters', () => {
    expect(withDevice('/api/controller', null, { brief: 'true' })).toBe(
      '/api/controller?brief=true',
    );
    expect(withDevice('/api/controller', 'tcp:7C1F', { brief: 'true' })).toBe(
      '/api/controller?device=tcp%3A7C1F&brief=true',
    );
  });
});
