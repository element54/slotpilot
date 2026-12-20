import { describe, expect, it } from 'vitest';
import type { TrackFile } from '../profiles';
import { ApiError } from './errors';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('manages track and race profiles', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    const track = {
      format: 'slotpilot.track',
      version: 2,
      name: 'Club',
      grid: 'past_line',
      devices: [{ id: 'sim', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
      lanes: [{ color: '#3b82f6', min_lap_s: 1.5 }],
    } as const;
    const race = {
      format: 'slotpilot.race',
      version: 1,
      name: 'Sprint',
      mode: { kind: 'laps', laps: 5 },
      finish: 'each_driver',
      pause: { running_lap: 'continue', race_clock: 'runs' },
    } as const;
    await api.tracks();
    await api.createTrack({ ...track, devices: [...track.devices], lanes: [...track.lanes] });
    await api.updateTrack('my club', {
      ...track,
      devices: [...track.devices],
      lanes: [...track.lanes],
    });
    await api.deleteTrack('club');
    await api.races();
    await api.createRace(race);
    await api.updateRace('sprint', race);
    await api.deleteRace('a/b');
    await api.track('standard');
    await api.race('laps-10');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/tracks',
      'POST /api/tracks',
      'PUT /api/tracks/my%20club',
      'DELETE /api/tracks/club',
      'GET /api/races',
      'POST /api/races',
      'PUT /api/races/sprint',
      'DELETE /api/races/a%2Fb',
      'GET /api/tracks/standard',
      'GET /api/races/laps-10',
    ]);
    expect(calls[5].init.body).toBe(JSON.stringify(race));
  });

  it('uploads, removes, copies and exports track logos', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const logo = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    await api.uploadTrackLogo('my club', logo);
    await api.deleteTrackLogo('a/b');
    await api.exportTrack('my club');
    const track = {
      format: 'slotpilot.track',
      version: 2,
      name: 'Copy',
      grid: 'past_line',
      devices: [{ id: 'sim', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
      lanes: [{ color: '#3b82f6', min_lap_s: 1.5 }],
    } satisfies TrackFile;
    await api.createTrack(track, 'my club');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'PUT /api/tracks/my%20club/logo',
      'DELETE /api/tracks/a%2Fb/logo',
      'GET /api/tracks/my%20club/export.json',
      'POST /api/tracks?logo_from=my%20club',
    ]);
    expect(calls[0].init.body).toBe(logo);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
  });

  it('knows why a profile cannot be deleted', async () => {
    const { api } = fakeApi(() => refusal(409, 'profile_in_use'));
    expect(await api.deleteRace('laps-10').catch((e: ApiError) => e.code)).toBe('profile_in_use');
  });
});
