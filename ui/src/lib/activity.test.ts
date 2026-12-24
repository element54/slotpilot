import { describe, expect, it } from 'vitest';
import type { Activity, ActivityDistance, ActivityPoint, ActivityTotals } from './api';
import {
  activityTiles,
  barAxis,
  barLabels,
  chartKinds,
  driven,
  gapText,
  lengthsMissing,
  nothingDriven,
  pointLabel,
  pointText,
  starterName,
  streakRuns,
} from './activity';
import { translate, type Language, type Translate } from './i18n';

const texts =
  (language: Language): Translate =>
  (key, params) =>
    translate(language, key, params);
const de = texts('de');
const en = texts('en');

const way = (mm: number | null, more: Partial<ActivityDistance> = {}): ActivityDistance => ({
  mm,
  approximate: false,
  laps_without: 0,
  ...more,
});
const totals = (laps: number, distance: ActivityDistance): ActivityTotals => ({
  laps,
  distance,
  races: 3,
  race_days: 2,
  drivers: 5,
});
const point = (period: string, races: number, training = 0, free = 0): ActivityPoint => ({
  period,
  races,
  training,
  free,
});
const month = { first: '2026-12-01', last: '2026-12-24' };
const none = { ...totals(0, way(0)), races: 0, race_days: 0, drivers: 0 };

describe('the way driven', () => {
  it('is in metres, from a kilometre on in kilometres, in the notation of the language', () => {
    expect(driven(way(812_500), 'de', de)).toBe('812,5\u00a0m');
    expect(driven(way(1_307_570_000), 'de', de)).toBe('1.307,6\u00a0km');
    expect(driven(way(1_307_570_000), 'en', en)).toBe('1,307.6\u00a0km');
    expect(driven(way(0), 'en', en)).toBe('0\u00a0km');
  });

  it('is said to be about as long, without false decimals, where lengths are guessed', () => {
    expect(driven(way(812_500, { approximate: true }), 'de', de)).toBe('rund 813\u00a0m');
    expect(driven(way(999_900, { approximate: true }), 'de', de)).toBe('rund 1,0\u00a0km');
    expect(driven(way(4_260_000, { approximate: true }), 'en', en)).toBe('about 4.3\u00a0km');
    expect(driven(way(1_307_570_000, { approximate: true }), 'en', en)).toBe('about 1,308\u00a0km');
  });

  it('is unknown without any length', () => {
    expect(driven(way(null, { laps_without: 12 }), 'de', de)).toBe('–');
  });
});

describe('the totals', () => {
  const tiles = (now: ActivityTotals, before: ActivityTotals | null) =>
    Object.fromEntries(
      activityTiles(
        { totals: now, before: before && { days: month, totals: before } },
        'de',
        de,
      ).map((tile) => [tile.id, tile]),
    );

  it('say how much more or less than before there is', () => {
    const shown = tiles(
      { ...totals(12_500, way(150_000_000)), races: 2 },
      totals(10_000, way(100_000_000)),
    );
    expect(shown.laps).toMatchObject({ label: 'Runden', value: '12.500' });
    expect(shown.laps.change).toEqual({ trend: 'more', text: '2.500 mehr', before: '10.000' });
    expect(shown.races.change).toEqual({ trend: 'less', text: '1 weniger', before: '3' });
    expect(shown.drivers.change).toEqual({ trend: 'same', text: 'unverändert', before: '5' });
    expect(shown.distance.change).toEqual({
      trend: 'more',
      text: '50,0\u00a0km mehr',
      before: '100,0\u00a0km',
    });
  });

  it('call less of a number fewer in English', () => {
    const shown = activityTiles(
      {
        totals: { ...totals(9, way(1_000)), races: 3 },
        before: { days: month, totals: totals(12, way(3_000)) },
      },
      'en',
      en,
    );
    expect(shown.map((tile) => tile.change?.text)).toEqual([
      '3 fewer',
      'unchanged',
      'unchanged',
      'unchanged',
      '2.0\u00a0m less',
    ]);
  });

  it('compare nothing without a period before', () => {
    expect(Object.values(tiles(none, null)).every((tile) => tile.change === null)).toBe(true);
  });

  it('compare ways only where both are whole', () => {
    const whole = totals(10, way(1_000_000));
    const lacking = totals(10, way(500_000, { laps_without: 5 }));
    const unknown = totals(10, way(null, { laps_without: 10 }));
    expect(tiles(whole, unknown).distance.change).toBeNull();
    expect(tiles(unknown, whole).distance.change).toBeNull();
    expect(tiles(whole, lacking).distance.change).toEqual({
      trend: null,
      text: '',
      before: '500,0\u00a0m',
    });
    const about = totals(10, way(3_000_000, { approximate: true }));
    expect(tiles(about, whole).distance.change?.text).toBe('rund 2,0\u00a0km mehr');
  });

  it('know when there is nothing at all, also not before', () => {
    expect(nothingDriven({ totals: none, before: null })).toBe(true);
    expect(nothingDriven({ totals: none, before: { days: month, totals: none } })).toBe(true);
    // Results without laps in the log still count.
    expect(nothingDriven({ totals: totals(0, way(0)), before: null })).toBe(false);
    expect(
      nothingDriven({ totals: none, before: { days: month, totals: totals(5, way(0)) } }),
    ).toBe(false);
  });

  it('miss the lengths of the lanes only if no lap has one', () => {
    expect(lengthsMissing(way(null, { laps_without: 7 }))).toBe(true);
    expect(lengthsMissing(way(5_000, { laps_without: 7 }))).toBe(false);
    expect(lengthsMissing(way(0))).toBe(false);
  });
});

describe('the chart of laps', () => {
  it('has an axis from 0 in whole round steps', () => {
    expect(barAxis([point('2026-12', 1)])).toEqual([1, 0]);
    expect(barAxis([point('2026-11', 3, 3, 1), point('2026-12', 2)])).toEqual([8, 6, 4, 2, 0]);
    expect(barAxis([point('2026', 41_000, 300, 20)])).toEqual([60_000, 40_000, 20_000, 0]);
    expect(barAxis([point('2026', 3_000_000)]).at(0)).toBeGreaterThanOrEqual(3_000_000);
  });

  it('shows only the kinds driven, always in one order', () => {
    expect(chartKinds([point('2026-11', 0, 4), point('2026-12', 3)])).toEqual([
      { kind: 'races', laps: 3 },
      { kind: 'training', laps: 4 },
    ]);
    expect(chartKinds([point('2026-12', 0)])).toEqual([]);
  });

  it('labels every bar with room, else some, always the last', () => {
    const labels = (count: number, width: number) =>
      barLabels(count, width, 72).map(({ index }) => index);
    expect(labels(3, 600)).toEqual([0, 1, 2]);
    expect(labels(12, 300)).toEqual([3, 7, 11]);
    expect(labels(36, 0)).toEqual([35]);
    expect(labels(0, 300)).toEqual([]);
    expect(barLabels(1, 0, 72)).toEqual([{ index: 0, at: 0.5, align: 'center' }]);
  });

  it('keeps the labels inside the chart and apart', () => {
    for (let count = 2; count <= 36; count += 1) {
      const [width, room] = [250, 72];
      const boxes = barLabels(count, width, room).map(({ at, align }) => {
        const begin = at * width - { start: 0, center: 0.5, end: 1 }[align] * room;
        return [begin, begin + room];
      });
      boxes.forEach(([begin, end], i) => {
        expect(begin).toBeGreaterThanOrEqual(i === 0 ? 0 : boxes[i - 1][1] - 0.001);
        expect(end).toBeLessThanOrEqual(width);
      });
    }
  });

  it('names months and years', () => {
    expect(pointLabel('2026-12', 'de')).toBe('Dez. 2026');
    expect(pointLabel('2026-12', 'en')).toBe('Dec 2026');
    expect(pointLabel('2026', 'en')).toBe('2026');
  });

  it('tells the laps of a bar by kind', () => {
    expect(pointText(point('2026-12', 1_200, 34), 'de', de)).toBe(
      'Dezember 2026: 1.234 Runden (Rennen: 1.200, Training und Qualifying: 34)',
    );
    expect(pointText(point('2025', 1), 'en', en)).toBe('2025: 1 lap (Races: 1)');
    expect(pointText(point('2025', 0), 'en', en)).toBe('2025: 0 laps');
  });
});

describe('the lists and the most of the track', () => {
  it('call a streak running only if the period reaches today', () => {
    const activity = (last: string | null) => ({ days: { first: null, last } }) as Activity;
    const streak = { wins: 3, wins_in_team: 0, first: '', last: '', running: true };
    expect(streakRuns(streak, activity(null), '2026-12-24')).toBe(true);
    expect(streakRuns(streak, activity('2026-12-24'), '2026-12-24')).toBe(true);
    expect(streakRuns(streak, activity('2026-11-30'), '2026-12-24')).toBe(false);
    expect(streakRuns({ ...streak, running: false }, activity(null), '2026-12-24')).toBe(false);
  });

  it('name a starter by the team, else by the driver', () => {
    const driver = { id: 1, name: 'Mia Lindqvist', short_name: 'MLI' };
    expect(starterName({ driver, team: 'Night Owls' }, en)).toBe('Night Owls');
    expect(starterName({ driver, team: null }, en)).toBe('Mia Lindqvist');
    expect(starterName({ driver: null, team: null }, en)).toBe('Unknown');
  });

  it('write a gap as a racing time', () => {
    expect(gapText(0.012)).toBe('0.012 s');
    expect(gapText(64.5)).toBe('1:04.500');
  });
});
