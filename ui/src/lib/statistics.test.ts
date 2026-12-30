import { describe, expect, it } from 'vitest';
import type { Params } from './i18n';
import type { StatisticsFigures, StatisticsLapPoint, StatisticsSpreadPoint } from './api';
import {
  bestPerDay,
  chartTrack,
  dayRange,
  dayTicks,
  dayX,
  fasterLap,
  lanesOn,
  leader,
  localDay,
  meanSpreadPerDay,
  noFilter,
  opensHere,
  periodInstants,
  periods,
  reactionTiles,
  runningBest,
  seriesPath,
  statisticsRange,
  trackNames,
  statisticsUrl,
  tracksOf,
  utcInstant,
  valueScale,
  valueY,
  type Period,
} from './statistics';

/** A local time as the service writes it, in UTC. */
const at = (year: number, month: number, day: number, hour = 18) =>
  utcInstant(new Date(year, month - 1, day, hour));

const lap = (
  started: string,
  time_s: number,
  lane: number | null = 1,
  track = 'home',
): StatisticsLapPoint => ({ track, result: 1, started_at: started, lane, time_s });

describe('track names', () => {
  it("are the tracks' own, with a number where a foreign one shares it", () => {
    const track = (id: string, name: string) => ({ id, name });
    const names = trackNames([
      track('foreign:b', 'Club'),
      track('foreign:a', 'Club'),
      track('foreign:c', 'Away'),
      track('home', 'Club'),
    ]);
    expect(Object.fromEntries(names)).toEqual({
      home: 'Club',
      'foreign:a': 'Club (2)',
      'foreign:b': 'Club (3)',
      'foreign:c': 'Away',
    });
  });
});

describe('periodInstants', () => {
  const now = new Date(2026, 0, 16, 9, 30);
  const of = (period: Period, from = '', to = '') => periodInstants({ period, from, to }, now);
  const local = (year: number, month: number, day = 1) =>
    utcInstant(new Date(year, month - 1, day));

  it('begins and ends months and years at local midnight', () => {
    expect(of('all')).toEqual({});
    expect(of('this_month')).toEqual({ from: local(2026, 1) });
    expect(of('last_month')).toEqual({ from: local(2025, 12), to: local(2026, 1) });
    expect(of('this_year')).toEqual({ from: local(2026, 1) });
    expect(of('last_year')).toEqual({ from: local(2025, 1), to: local(2026, 1) });
    expect(of('last_12_months')).toEqual({ from: local(2025, 1, 16) });
  });

  it('counts the last day of a period chosen whole', () => {
    expect(of('custom', '2026-03-01', '2026-03-31')).toEqual({
      from: local(2026, 3),
      to: local(2026, 4),
    });
    expect(of('custom', '', '2026-03-31')).toEqual({ to: local(2026, 4) });
  });
});

describe('statisticsRange', () => {
  it('asks for everything without a filter', () => {
    expect(statisticsRange(noFilter)).toEqual({});
  });

  it('asks for a period by its name, so that the calendar of the service decides', () => {
    for (const period of periods) {
      if (period === 'all' || period === 'custom') continue;
      expect(statisticsRange({ ...noFilter, period })).toEqual({ period });
    }
  });

  it('asks for the days chosen as instants', () => {
    const filter = { ...noFilter, period: 'custom' as const, from: '2026-03-01', to: '2026-03-31' };
    expect(statisticsRange(filter)).toEqual({
      from: utcInstant(new Date(2026, 2, 1)),
      to: utcInstant(new Date(2026, 3, 1)),
    });
  });

  it('names the series if one is chosen', () => {
    expect(statisticsRange({ ...noFilter, series: '4' })).toEqual({ series: 4 });
  });

  it('names the track if one is chosen', () => {
    expect(statisticsRange({ ...noFilter, track: 'home' })).toEqual({ track: 'home' });
  });

  it('writes instants without fractions of a second', () => {
    expect(utcInstant(new Date(Date.UTC(2026, 0, 2, 3, 4, 5, 678)))).toBe('2026-01-02T03:04:05Z');
  });
});

describe('the best lap per race day', () => {
  const points = [
    lap(at(2026, 3, 1), 4.2, 1),
    lap(at(2026, 3, 1, 20), 4.1, 2),
    lap(at(2026, 3, 8), 4.3, 1),
    lap(at(2026, 3, 15), 4.0, 2),
    lap(at(2026, 3, 15), 3.5, 1, 'club'),
  ];

  it('takes the best of each local day on the track', () => {
    expect(bestPerDay(points, 'home', null)).toEqual([
      { day: '2026-03-01', value: 4.1 },
      { day: '2026-03-08', value: 4.3 },
      { day: '2026-03-15', value: 4.0 },
    ]);
  });

  it('takes one lane only if asked', () => {
    expect(bestPerDay(points, 'home', 1)).toEqual([
      { day: '2026-03-01', value: 4.2 },
      { day: '2026-03-08', value: 4.3 },
    ]);
    expect(lanesOn(points, 'home')).toEqual([1, 2]);
  });

  it('keeps the best so far where it improved', () => {
    expect(runningBest(bestPerDay(points, 'home', null))).toEqual([
      { day: '2026-03-01', value: 4.1 },
      { day: '2026-03-15', value: 4.0 },
    ]);
  });

  it('groups by the local day', () => {
    expect(localDay(at(2026, 3, 1, 23))).toBe('2026-03-01');
    expect(localDay(at(2026, 3, 2, 0))).toBe('2026-03-02');
  });
});

describe('the spread per race day', () => {
  const spread = (started: string, spread_s: number, track = 'home'): StatisticsSpreadPoint => ({
    track,
    result: 1,
    kind: 'race',
    started_at: started,
    spread_s,
  });

  it('is the mean of the day’s runs, of one track or every track', () => {
    const points = [
      spread(at(2026, 3, 1), 0.05),
      spread(at(2026, 3, 1, 20), 0.07),
      spread(at(2026, 3, 8), 0.2, 'club'),
    ];
    expect(meanSpreadPerDay(points, 'home')).toEqual([{ day: '2026-03-01', value: 0.06 }]);
    expect(meanSpreadPerDay(points, '')).toHaveLength(2);
  });
});

describe('tracks of a chart', () => {
  const tracks = [
    { id: 'home', name: 'Home' },
    { id: 'club', name: 'Club' },
  ];

  it('lists the tracks driven, by name', () => {
    expect(tracksOf([lap('x', 1), lap('y', 1, 1, 'club'), lap('z', 1, 1, 'gone')], tracks)).toEqual(
      [
        { id: 'club', name: 'Club' },
        { id: 'gone', name: 'gone' },
        { id: 'home', name: 'Home' },
      ],
    );
  });

  it('shows the track picked, else the filter’s, else the first', () => {
    expect(chartTrack('club', 'home', tracks)).toBe('club');
    expect(chartTrack('', 'home', tracks)).toBe('home');
    expect(chartTrack('gone', 'gone', tracks)).toBe('home');
    expect(chartTrack('', '', [])).toBe('');
  });
});

describe('the chart', () => {
  const series = [
    { day: '2026-03-01', value: 4.1 },
    { day: '2026-03-11', value: 4.3 },
    { day: '2026-03-21', value: 4.0 },
  ];
  const days = dayRange([series])!;

  it('spans the days of every series', () => {
    expect(days).toEqual(['2026-03-01', '2026-03-21']);
    expect(dayRange([[]])).toBeNull();
    expect(dayX('2026-03-11', days, 100)).toBe(50);
    expect(dayX('2026-03-01', ['2026-03-01', '2026-03-01'], 100)).toBe(50);
  });

  it('has an axis in round steps, also for small spreads', () => {
    expect(valueScale([series])).toEqual({ min: 4, max: 4.3, step: 0.1 });
    expect(
      valueScale([
        [
          { day: 'd', value: 0.043 },
          { day: 'e', value: 0.061 },
        ],
      ]),
    ).toEqual({
      min: 0.04,
      max: 0.07,
      step: 0.01,
    });
    expect(valueY(4.4, { min: 4, max: 4.4, step: 0.1 }, 100)).toBe(0);
  });

  it('draws lines and steps held to the end', () => {
    const scale = { min: 4, max: 4.4, step: 0.1 };
    expect(seriesPath(series, scale, days, 100, 40)).toBe('M0 30L50 10L100 40');
    expect(seriesPath(runningBest(series), scale, days, 100, 40, true)).toBe('M0 30H100V40H100');
  });

  it('writes the first, the last and some days between', () => {
    expect(dayTicks(days)).toEqual([
      '2026-03-01',
      '2026-03-05',
      '2026-03-09',
      '2026-03-13',
      '2026-03-17',
      '2026-03-21',
    ]);
    expect(dayTicks(['2026-03-01', '2026-03-02'])).toEqual(['2026-03-01', '2026-03-02']);
    expect(dayTicks(['2026-03-01', '2026-03-01'])).toEqual(['2026-03-01']);
  });
});

describe('the comparison', () => {
  const figures = (wins: number, disqualified: number): StatisticsFigures => ({
    races: 5,
    races_in_team: 0,
    wins,
    wins_in_team: 0,
    podiums: 3,
    podiums_in_team: 0,
    disqualified,
    laps: 100,
    best_reaction_s: null,
    mean_reaction_s: null,
  });

  it('marks who leads a figure, fewer disqualifications leading', () => {
    expect(leader('wins', figures(3, 0), figures(1, 0))).toBe(0);
    expect(leader('wins', figures(1, 0), figures(3, 0))).toBe(1);
    expect(leader('races', figures(1, 0), figures(3, 0))).toBeNull();
    expect(leader('disqualified', figures(1, 2), figures(1, 0))).toBe(1);
  });

  it('marks the faster best lap', () => {
    expect(fasterLap(4.0, 4.1)).toBe(0);
    expect(fasterLap(4.2, 4.1)).toBe(1);
    expect(fasterLap(4.2, null)).toBeNull();
  });
});

describe('reaction times', () => {
  const figures: StatisticsFigures = {
    races: 2,
    races_in_team: 0,
    wins: 1,
    wins_in_team: 0,
    podiums: 2,
    podiums_in_team: 0,
    disqualified: 0,
    laps: 20,
    best_reaction_s: 0.25,
    mean_reaction_s: 0.2995,
  };

  it('show the best and the mean as times', () => {
    expect(reactionTiles(figures)).toEqual([
      { id: 'best', value: '0.250' },
      { id: 'mean', value: '0.300' },
    ]);
  });

  it('show nothing without any, as in results saved before they were kept', () => {
    expect(reactionTiles({ ...figures, best_reaction_s: null, mean_reaction_s: null })).toEqual([]);
  });
});

describe('links to statistics', () => {
  it('have a path of their own', () => {
    expect(statisticsUrl('driver', 7)).toBe('/statistics/7/driver');
    expect(statisticsUrl('team', 4)).toBe('/statistics/4/team');
  });

  it('open in the page on a plain click only', () => {
    const click = { button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false };
    expect(opensHere(click)).toBe(true);
    expect(opensHere({ ...click, ctrlKey: true })).toBe(false);
    expect(opensHere({ ...click, button: 1 })).toBe(false);
  });
});
