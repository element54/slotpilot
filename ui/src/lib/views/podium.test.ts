import { describe, expect, it } from 'vitest';
import type { Params } from '../i18n';
import type { Lane, Podium, PodiumEntry } from '../protocol';
import {
  averageLapMs,
  entryResult,
  fastestEntry,
  gapText,
  initials,
  isOwnEntry,
  ownCompetitors,
  podiumLayout,
  podiumSteps,
  recordName,
} from './podium';
import { driverRef } from '../testDrivers';

const driver = driverRef;

const entry = (position: number, more: Partial<PodiumEntry> = {}): PodiumEntry => ({
  position,
  lane: position - 1,
  driver: driver(position, `Driver ${position}`),
  laps: 40,
  time_ms: 245_312 + (position - 1) * 3_418,
  best_lap_ms: 5_874 + position,
  disqualified: false,
  team: null,
  melody: null,
  car: null,
  ...more,
});

const podium = (entries: PodiumEntry[], ranking: Podium['ranking'] = 'race'): Podium => ({
  ranking,
  entries,
  track_record: null,
});

const t = (key: string, params?: Params) => (params ? `${key}(${JSON.stringify(params)})` : key);

describe('podiumLayout', () => {
  it('puts up to three drivers on the podium and more into a list', () => {
    expect(podiumLayout(podium([entry(1)]))).toBe('podium');
    expect(podiumLayout(podium([entry(1), entry(2), entry(3)]))).toBe('podium');
    expect(podiumLayout(podium([entry(1), entry(2), entry(3), entry(4)]))).toBe('list');
  });
});

describe('podiumSteps', () => {
  it('stands second, first and third from left to right', () => {
    const steps = podiumSteps(podium([entry(1), entry(2), entry(3)]));
    expect(steps.map((s) => [s.entry?.position, s.step])).toEqual([
      [2, 2],
      [1, 1],
      [3, 3],
    ]);
  });

  it('keeps the steps nobody stands on, empty', () => {
    const places = (count: number) =>
      podiumSteps(podium([1, 2, 3].slice(0, count).map((position) => entry(position)))).map((s) => [
        s.step,
        s.entry?.position ?? null,
      ]);
    expect(places(2)).toEqual([
      [2, 2],
      [1, 1],
      [3, null],
    ]);
    expect(places(1)).toEqual([
      [2, null],
      [1, 1],
      [3, null],
    ]);
  });
});

describe('gapText', () => {
  it('gives the winner none and the others laps or time behind', () => {
    const race = podium([
      entry(1),
      entry(2),
      entry(3, { laps: 39 }),
      entry(4, { laps: 37 }),
      entry(5, { time_ms: null }),
    ]);
    expect(race.entries.map((e) => gapText(e, race, t))).toEqual([
      '',
      '+3.418',
      'gap.laps({"count":1})',
      'gap.laps({"count":3})',
      '–',
    ]);
  });

  it('gives the marks behind on the same laps after a metre lap', () => {
    const race = podium([
      entry(1, { metre_lap: 47, time_ms: 250_000 }),
      entry(2, { metre_lap: 12, time_ms: 240_000 }),
      entry(3, { metre_lap: 47, time_ms: 255_000 }),
      entry(4, { laps: 39, metre_lap: 80 }),
    ]);
    expect(race.entries.map((e) => gapText(e, race, t))).toEqual([
      '',
      'gap.marks({"count":35})',
      '+5.000',
      'gap.laps({"count":1})',
    ]);
  });

  it('marks a disqualified driver', () => {
    const race = podium([entry(1), entry(2, { disqualified: true })]);
    expect(gapText(race.entries[1], race, t)).toBe('winner.disqualified');
  });

  it('compares best laps after a qualifying', () => {
    const qualifying = podium(
      [
        entry(1, { best_lap_ms: 5_874, time_ms: null }),
        entry(2, { best_lap_ms: 5_998, time_ms: null }),
        entry(3, { best_lap_ms: null, time_ms: null }),
      ],
      'qualifying',
    );
    expect(qualifying.entries.map((e) => gapText(e, qualifying, t))).toEqual(['', '+0.124', '–']);
  });

  it('gives no gap after a consistency race, which places by the spread, but the time', () => {
    const consistency = podium(
      [entry(1, { laps: 30, time_ms: 120_000 }), entry(2, { laps: 40, time_ms: 100_500 })],
      'consistency',
    );
    expect(consistency.entries.map((e) => gapText(e, consistency, t))).toEqual(['', '1:40.500']);
  });
});

describe('fastestEntry', () => {
  it('finds the fastest lap, the earlier classified on a tie', () => {
    const race = podium([
      entry(1, { best_lap_ms: 5_900 }),
      entry(2, { best_lap_ms: 5_874 }),
      entry(3, { best_lap_ms: 5_874 }),
    ]);
    expect(fastestEntry(race)?.position).toBe(2);
    expect(fastestEntry(podium([entry(1, { best_lap_ms: null })]))).toBeNull();
  });
});

describe('averageLapMs', () => {
  it('divides the total time by the laps', () => {
    expect(averageLapMs(entry(1, { laps: 40, time_ms: 245_240 }))).toBe(6_131);
    expect(averageLapMs(entry(1, { laps: 0, time_ms: null }))).toBeNull();
  });
});

describe('isOwnEntry', () => {
  const lanes = [{ driver: driver(7, 'Jonas') }, { driver: driver(8, 'Mia') }] as Lane[];

  it('marks the entries of the chosen lanes, none when all lanes show', () => {
    expect(isOwnEntry(entry(1, { lane: 1 }), [1], lanes)).toBe(true);
    expect(isOwnEntry(entry(1, { lane: 0 }), [1], lanes)).toBe(false);
    expect(isOwnEntry(entry(1, { lane: 1 }), null, lanes)).toBe(false);
  });

  it('goes by the driver on the chosen lane in a race in heats', () => {
    const overall = entry(1, { lane: null, driver: driver(8, 'Mia') });
    expect(isOwnEntry(overall, [1], lanes)).toBe(true);
    expect(isOwnEntry(overall, [0], lanes)).toBe(false);
  });
});

describe('recordName', () => {
  const record = { time_ms: 5_500, previous_ms: 5_600 };
  const teams = podium([
    entry(1, { lane: 0, team: 'Team A' }),
    entry(2, { lane: 1, team: 'Team B', driver: driver(4, 'Bea') }),
  ]);

  it('names the driver who drove the record, not the winning team', () => {
    expect(recordName({ ...record, lane: 1, driver: driver(5, 'Carl') }, teams, t)).toBe('Carl');
  });

  it('without a driver names the team of the lane, else the lane', () => {
    expect(recordName({ ...record, lane: 1, driver: null }, teams, t)).toBe('Team B');
    expect(recordName({ ...record, lane: 2, driver: null }, teams, t)).toBe(
      'lane.name({"number":3})',
    );
    expect(recordName({ ...record, lane: null, driver: null }, teams, t)).toBe('–');
  });
});

describe('initials', () => {
  it('takes the first letters of up to two words', () => {
    expect(initials('Jonas')).toBe('J');
    expect(initials('mia  van der Berg')).toBe('MV');
    expect(initials('  ')).toBe('');
  });
});

describe('ownCompetitors', () => {
  const lanes = [
    { driver: driver(7, 'Jonas'), team: { id: 3, name: 'Blue' } },
    { driver: driver(8, 'Mia'), team: null },
  ] as unknown as Lane[];

  it('names the drivers of the chosen lanes in a series of drivers', () => {
    expect(ownCompetitors(null, lanes, 'drivers')).toEqual([]);
    expect(ownCompetitors([0], lanes, 'drivers')).toEqual([7]);
    expect(ownCompetitors([0, 1], lanes, 'drivers')).toEqual([7, 8]);
  });

  it('names the saved teams of the chosen lanes in a series of teams', () => {
    expect(ownCompetitors(null, lanes, 'teams')).toEqual([]);
    expect(ownCompetitors([0], lanes, 'teams')).toEqual([3]);
    expect(ownCompetitors([1], lanes, 'teams')).toEqual([]);
  });
});

describe('entryResult', () => {
  it('gives the winner laps and time, or laps and metre lap', () => {
    const race = podium([entry(1), entry(2)]);
    expect(entryResult(race.entries[0], race, 3, t)).toBe(
      'winner.laps_time({"count":40,"time":"4:05.312"})',
    );
    const metre = podium([entry(1, { metre_lap: 47 }), entry(2, { metre_lap: 3 })]);
    expect(entryResult(metre.entries[0], metre, 3, t)).toBe(
      'winner.laps_metre_lap({"laps":"40,047"})',
    );
  });

  it('gives the others their gap, with their metre lap once entered', () => {
    const race = podium([entry(1), entry(2, { laps: 38 })]);
    expect(entryResult(race.entries[1], race, 3, t)).toBe('gap.laps({"count":2})');
    const metre = podium([
      entry(1, { metre_lap: 47 }),
      entry(2, { laps: 38, metre_lap: 3 }),
      entry(3, { laps: 38, metre_lap: 0, disqualified: true }),
    ]);
    expect(entryResult(metre.entries[1], metre, 3, t)).toBe(
      'winner.gap_metre_lap({"gap":"gap.laps({\\"count\\":2})","laps":"38,003"})',
    );
    expect(entryResult(metre.entries[2], metre, 3, t)).toBe('winner.disqualified');
  });
});
