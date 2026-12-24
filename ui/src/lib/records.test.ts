import { describe, expect, it } from 'vitest';
import type { RecordLap, TrackRecords } from './api';
import { translate } from './i18n';
import { recordLapText, recordName, recordRows, shownLists, shownTrack } from './records';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

function lap(time_s: number, extra: Partial<RecordLap> = {}): RecordLap {
  return {
    time_s,
    lane: 1,
    driver: { id: 7, name: 'Anna', short_name: 'ANN' },
    car: { id: 3, name: 'GT3' },
    lap: 4,
    result: 12,
    kind: 'race',
    heat: null,
    mini: false,
    started_at: '2026-12-06T14:00:00Z',
    name: null,
    ...extra,
  };
}

function track(id: string, name: string): TrackRecords {
  const fastest = lap(3.9);
  return {
    track: { id, name },
    fastest,
    drivers: [fastest, lap(4.15, { driver: { id: 8, name: 'Bert', short_name: 'BER' } })],
    cars: [fastest],
    lanes: [fastest, lap(4.2, { lane: 2, driver: null })],
    sectors: [],
    top_speeds: [],
  };
}

describe('shownTrack', () => {
  const records = [track('club', 'Club'), track('home', 'Home')];

  it('shows the track asked for, else the chosen one, else the first', () => {
    expect(shownTrack(records, 'home', 'club')?.track.id).toBe('home');
    expect(shownTrack(records, null, 'home')?.track.id).toBe('home');
    expect(shownTrack(records, null, 'gone')?.track.id).toBe('club');
    expect(shownTrack(records, 'gone', null)?.track.id).toBe('club');
    expect(shownTrack([], null, 'home')).toBeNull();
  });
});

describe('recordRows', () => {
  it('ranks the laps of a list with the gap to the track record', () => {
    const rows = recordRows(track('home', 'Home'), 'drivers');
    expect(rows.map((row) => [row.position, row.lap.time_s, row.gap_s])).toEqual([
      [1, 3.9, null],
      [2, 4.15, 0.25],
    ]);
  });
});

describe('sectors and top speeds', () => {
  it('are listed only where the track has them, without a gap', () => {
    const plain = track('home', 'Home');
    expect(shownLists(plain)).toEqual(['drivers', 'cars', 'lanes']);
    const timed = {
      ...plain,
      sectors: [lap(1.5, { sector: 1 }), lap(2.5, { sector: 2 })],
      top_speeds: [lap(0, { speed_m_s: 4.5 })],
    };
    expect(shownLists(timed)).toEqual(['drivers', 'cars', 'lanes', 'sectors', 'top_speeds']);
    expect(recordRows(timed, 'sectors').map((row) => [row.position, row.gap_s])).toEqual([
      [1, null],
      [2, null],
    ]);
    expect(recordName(lap(1.5, { lane: 2, sector: 3 }), 'sectors', t)).toBe('Lane 2 · S3');
    expect(recordName(lap(0, { speed_m_s: 4 }), 'top_speeds', t)).toBe('Anna');
  });
});

describe('recordName', () => {
  it('names the driver, the car or the lane of a list', () => {
    expect(recordName(lap(4), 'drivers', t)).toBe('Anna');
    expect(recordName(lap(4), 'cars', t)).toBe('GT3');
    expect(recordName(lap(4, { lane: 2 }), 'lanes', t)).toBe('Lane 2');
  });

  it('says that a driver is unknown, and nothing of a missing car', () => {
    expect(recordName(lap(4, { driver: null }), 'drivers', t)).toBe('Unknown');
    expect(recordName(lap(4, { car: null }), 'cars', t)).toBe('–');
  });
});

describe('recordLapText', () => {
  it('names the lap of the run, with a dash if it is not known', () => {
    expect(recordLapText(lap(4), t)).toBe('lap 4');
    expect(recordLapText(lap(4, { lap: null }), t)).toBe('lap –');
  });
});
