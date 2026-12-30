import { describe, expect, it } from 'vitest';
import { eventLabel } from './analysis';
import type { ResultEntry, ResultEvent, ResultSummary, StatisticsBestLap } from './api';
import { translate } from './i18n';
import {
  groupRuns,
  lapsByRun,
  mostConsistent,
  raceProfileName,
  resultLength,
  resultTitle,
  runChoices,
  runTitle,
  runsLabel,
  eventRun,
  withName,
  markedLapTimes,
  bestReaction,
  formatReaction,
  hasReactions,
  formatStartGap,
  hasStartGaps,
  missedFinish,
} from './results';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

function summary(id: number, run: string, extra: Partial<ResultSummary> = {}): ResultSummary {
  return {
    id,
    run,
    name: null,
    kind: 'race',
    heat: null,
    started_at: '2026-12-06T14:00:00Z',
    ended_at: '2026-12-06T14:05:00Z',
    track: { id: 'home', name: 'Home' },
    race_profile: { id: 'short', name: 'Short' },
    length: { kind: 'laps', laps: 10 },
    winner: null,
    entries: 2,
    ...extra,
  };
}

describe('results', () => {
  it('mark who did not reach the finish of a race', () => {
    const of = (entry: object, result: object = {}) =>
      missedFinish({ kind: 'race', ...result }, { finished: false, disqualified: false, ...entry });
    expect(of({})).toBe(true);
    expect(of({}, { kind: 'heat' })).toBe(true);
    expect(of({ finished: true })).toBe(false);
    expect(of({ disqualified: true })).toBe(false);
    // Nobody crosses a finish in practice or a knock-out race, nor in a race
    // that ended with the metre lap, whichever mark the car stopped at.
    expect(of({}, { kind: 'practice' })).toBe(false);
    expect(of({}, { ranking: 'knockout' })).toBe(false);
    expect(of({ metre_lap: 47 })).toBe(false);
    expect(of({ metre_lap: 0 }, { kind: 'heat' })).toBe(false);
    // Nor in a heat ended so after which nobody owed a metre lap.
    expect(of({}, { kind: 'heat', metre_lap_end: true })).toBe(false);
  });

  it('names a result by its kind and heat', () => {
    expect(resultTitle(summary(1, 'a'), t)).toBe('Race');
    expect(resultTitle(summary(1, 'a', { kind: 'practice' }), t)).toBe('Practice');
    expect(
      resultTitle(summary(1, 'a', { kind: 'heat', heat: { number: 3, round: 'heats' } }), t),
    ).toBe('Race in heats: heat 3');
    expect(
      resultTitle(summary(1, 'a', { kind: 'heat', heat: { number: 4, round: 'final' } }), t),
    ).toBe('Race in heats: final (heat 4)');
    expect(resultTitle(summary(1, 'a', { kind: 'meeting' }), t)).toBe('Race in heats: overall');
    expect(resultTitle(summary(1, 'a', { mini: true }), t)).toBe('Mini race');
  });

  it("titles a best lap of the statistics by its run's name, as the list does", () => {
    const lap: StatisticsBestLap = {
      track: { id: 'home', name: 'Home' },
      time_s: 4.1,
      result: 3,
      kind: 'heat',
      heat: { number: 3, round: 'heats' },
      name: 'Club race',
      started_at: '2026-12-06T14:00:00Z',
      lane: 1,
      driver: null,
      car: null,
    };
    expect(resultTitle(lap, t, lap.name)).toBe('Club race · Heat 3');
    const unnamed: StatisticsBestLap = { ...lap, name: null };
    expect(resultTitle(unnamed, t, unnamed.name)).toBe('Race in heats: heat 3');
  });

  it('puts the name of the run first, with the heat short', () => {
    const named = (extra: Partial<ResultSummary>) =>
      resultTitle(summary(1, 'a', extra), t, 'Club race');
    expect(named({})).toBe('Club race · Race');
    expect(named({ kind: 'qualifying' })).toBe('Club race · Qualifying');
    expect(named({ kind: 'heat', heat: { number: 3, round: 'heats' } })).toBe('Club race · Heat 3');
    expect(named({ kind: 'heat', heat: { number: 4, round: 'final' } })).toBe(
      'Club race · Final (heat 4)',
    );
    expect(named({ kind: 'meeting' })).toBe('Club race · Overall');
    expect(named({ mini: true })).toBe('Club race · Mini race');
    // Without a name, as before; a name in the summary is not read by itself.
    expect(resultTitle(summary(1, 'a', { name: 'Club race' }), t, null)).toBe('Race');
    expect(resultTitle(summary(1, 'a'), t, '')).toBe('Race');
  });

  it('puts a name before any title', () => {
    expect(withName('Club race', 'Race result', t)).toBe('Club race · Race result');
    expect(withName(null, 'Race result', t)).toBe('Race result');
    expect(withName(undefined, 'Race result', t)).toBe('Race result');
  });

  it('names the race profile, or none for a mini race', () => {
    expect(raceProfileName(summary(1, 'a'), t)).toBe('Short');
    expect(
      raceProfileName(summary(1, 'a', { mini: true, race_profile: { id: '', name: '' } }), t),
    ).toBe('Mini race');
  });

  it('describes the length', () => {
    expect(resultLength({ kind: 'laps', laps: 10 }, t)).toBe('10 laps');
    expect(resultLength({ kind: 'time', duration_s: 300 }, t)).toBe('05:00');
    expect(resultLength(null, t)).toBe('');
  });

  it('finds the most consistent driver among those rated and not disqualified', () => {
    const rated = (spread_s: number | null) => ({
      spread_s,
      counted: 6,
      left_out: 0,
      race_spread_s: null,
    });
    const entries = [
      { disqualified: false },
      { disqualified: true },
      { disqualified: false },
      { disqualified: false },
    ];
    const consistency = [rated(0.2), rated(0.01), rated(null), rated(0.1)];
    expect(mostConsistent(entries, consistency)).toBe(3);
    // Of equal spreads the better placed.
    expect(mostConsistent(entries, [rated(0.1), rated(0.1), rated(0.1), rated(0.1)])).toBe(0);
    expect(mostConsistent(entries, [rated(null), rated(0.1), rated(null), rated(null)])).toBe(null);
    expect(mostConsistent(entries, [])).toBe(null);
  });

  it('groups the results of a run, overall result first', () => {
    const list = [
      summary(5, 'm', { kind: 'meeting' }),
      summary(4, 'm', { kind: 'heat' }),
      summary(3, 'r'),
      summary(2, 'm', { kind: 'heat' }),
    ];
    expect(groupRuns(list).map((group) => group.map((r) => r.id))).toEqual([[5, 4, 2], [3]]);
  });

  it('marks the best lap of each driver', () => {
    expect(markedLapTimes([4.2, 4.0, 4.1])).toEqual([
      { lap: 1, time: 4.2, best: false, offPace: false },
      { lap: 2, time: 4.0, best: true, offPace: false },
      { lap: 3, time: 4.1, best: false, offPace: false },
    ]);
    expect(markedLapTimes([])).toEqual([]);
    // Laps whose times do not count are none's best.
    const laps = markedLapTimes([1.2, 4.0, 4.1, 0.9], [1, 4]);
    expect(laps.map((lap) => lap.best)).toEqual([false, true, false, false]);
    expect(laps.map((lap) => lap.offPace)).toEqual([true, false, false, true]);
    expect(markedLapTimes([1.2], [1])[0].best).toBe(false);
  });

  it('shows the reaction column only when an entry has a reaction', () => {
    expect(hasReactions([{}, { reaction_s: 0.412 }])).toBe(true);
    expect(hasReactions([{}, {}])).toBe(false);
    expect(hasReactions([])).toBe(false);
  });

  it('writes a reaction time to the millisecond, a dash without', () => {
    expect(formatReaction(0.412)).toBe('0.412');
    expect(formatReaction(1.05)).toBe('1.050');
    expect(formatReaction(undefined)).toBe('–');
  });

  it('shows the start gap column only in a pursuit race', () => {
    expect(hasStartGaps([{ start_gap_s: 0 }, { start_gap_s: 4.2 }])).toBe(true);
    expect(hasStartGaps([{}, {}])).toBe(false);
    expect(hasStartGaps([])).toBe(false);
  });

  it('writes a start gap like other seconds, a dash without', () => {
    expect(formatStartGap(4.2)).toBe('4.200');
    expect(formatStartGap(65.3)).toBe('1:05.300');
    expect(formatStartGap(0)).toBe('0.000');
    expect(formatStartGap(undefined)).toBe('–');
  });

  it('finds the best reaction', () => {
    expect(bestReaction([{ reaction_s: 0.5 }, {}, { reaction_s: 0.412 }])).toBe(0.412);
    expect(bestReaction([{}, {}])).toBeNull();
  });
});

describe('the runs of a qualifying by turns', () => {
  const entry = (runs: [run: number, lane: number, laps: number][]) =>
    ({
      lap_times_s: runs.flatMap(([, , laps]) => Array(laps).fill(4)),
      runs: runs.map(([run, lane, laps]) => ({ run, lane, laps, timed_laps: laps })),
    }) as unknown as ResultEntry;

  const groups = (entries: ResultEntry[]) => ({ kind: 'qualifying' as const, entries });

  it('are the stints of a practice whose drivers changed', () => {
    const mia = entry([
      [1, 1, 3],
      [4, 1, 2],
    ]);
    mia.runs![1].car = { id: 8, name: 'Porsche' };
    const entries = [mia, entry([[2, 2, 1]])];
    expect(lapsByRun({ kind: 'practice', entries }, mia, t)).toEqual([
      { title: 'Stint 1 · Lane 1', first: 1, laps: 3 },
      { title: 'Stint 2 · Lane 1 · Porsche', first: 4, laps: 2 },
    ]);
  });

  it('split the laps of a driver who drove several, each by its group and lane', () => {
    const anna = entry([
      [1, 1, 3],
      [3, 2, 2],
    ]);
    const entries = [anna, entry([[1, 2, 3]]), entry([[2, 1, 3]])];
    expect(runChoices(groups(entries), anna, t)).toEqual([
      { run: 1, label: 'Group 1 · Lane 1' },
      { run: 3, label: 'Group 3 · Lane 2' },
    ]);
    expect(lapsByRun(groups(entries), anna, t)).toEqual([
      { title: 'Group 1 · Lane 1', first: 1, laps: 3 },
      { title: 'Group 3 · Lane 2', first: 4, laps: 2 },
    ]);
  });

  it('leave nothing to choose where everyone drove once', () => {
    const entries = [entry([[1, 1, 3]]), entry([[2, 1, 3]])];
    expect(runChoices(groups(entries), entries[1], t)).toEqual([]);
    expect(lapsByRun(groups(entries), entries[1], t)).toEqual([{ title: null, first: 1, laps: 3 }]);
    const before = { lap_times_s: [4, 4] } as ResultEntry;
    expect(lapsByRun(groups([before]), before, t)).toEqual([{ title: null, first: 1, laps: 2 }]);
    // One after another there is no group.
    expect(runTitle(entries, 2, t)).toBe('Run 2');
  });

  it('are told at each event of the log, but not the stints of a practice', () => {
    const seat = (run: number, lane: number) => ({ run, lane, laps: [], lap_times_s: [] });
    const entry = (lane: number, ...runs: number[]) =>
      ({ lane, runs: runs.map((run) => seat(run, lane)) }) as unknown as ResultEntry;
    const groups = {
      kind: 'qualifying' as const,
      entries: [entry(1, 1), entry(2, 1), entry(1, 2)],
    };
    expect(runsLabel(groups)).toBe('log.column.group');
    expect(eventRun(groups, { run: 2 }, t)).toBe('Group 2');
    expect(eventRun(groups, {}, t)).toBe('');
    const alone = { kind: 'qualifying' as const, entries: [entry(1, 1), entry(1, 2)] };
    expect(runsLabel(alone)).toBe('log.column.run');
    expect(runsLabel({ ...groups, kind: 'practice' })).toBeNull();
    expect(runsLabel({ kind: 'qualifying', entries: [{ lane: 1 } as ResultEntry] })).toBeNull();
    const discarded = { kind: 'heat_discarded', run: 2, lane: null, lap: 0 } as ResultEvent;
    const said = (entries: ResultEntry[]) =>
      eventLabel({ ...discarded, time_s: null, duration_s: null }, () => '', t, [], [], entries);
    expect(said(groups.entries)).toBe('group discarded, to be driven again');
    expect(said(alone.entries)).toBe('run discarded, to be driven again');
  });
});
