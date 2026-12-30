import { describe, expect, it } from 'vitest';
import type {
  Entrant,
  Fuel,
  Heat,
  Meeting,
  Podium,
  Snapshot,
  StartLights,
  Tires,
} from '../protocol';
import {
  nextGauges,
  nextSeats,
  ownDrivers,
  qualifyingSoFar,
  resultScreen,
  roundSoFar,
  rowsShown,
  sideRows,
} from './heatScreen';
import { driverRef } from '../testDrivers';

const entrant = (id: number, team: string | null = null): Entrant => ({
  driver: driverRef(id, `Driver ${id}`),
  car: null,
  team:
    team === null
      ? null
      : { id: null, name: team, short_name: 'TEA', spoken_name: null, melody: null },
  drivers: [],
});

const heat = (round: Heat['round'], seats: [number, number][], driven = false): Heat => ({
  round,
  seats: seats.map(([lane, driver]) => ({ lane, driver, fuel: null })),
  driven,
});

const standing = (driver: number, laps: number, time_ms: number) => ({
  driver,
  laps,
  time_ms,
  best_lap_ms: laps > 0 ? 4_000 : null,
  finalist: false,
  heats: laps > 0 ? 1 : 0,
});

const meeting = (heats: Heat[], current: number | null, rounds: Meeting['rounds']): Meeting => ({
  format: { format: 'rotation', rotation: 'sequential' },
  order: 'manual',
  qualifying_result: false,
  entrants: [entrant(1), entrant(2, 'Racers'), entrant(3)],
  heats,
  current_heat: current,
  shown_heat: current === null ? null : current - 1,
  standings: [],
  rounds,
});

const empty: Podium = { ranking: 'race', entries: [], track_record: null };
const prelims: Meeting['rounds'][number] = {
  round: 'heats',
  standings: [standing(2, 5, 21_000), standing(1, 4, 20_000), standing(3, 0, 0)],
};

describe('resultScreen', () => {
  const plan = meeting([heat('heats', [[0, 1]], true)], 1, [prelims]);
  const won: Podium = {
    ...empty,
    entries: [
      {
        position: 1,
        lane: 0,
        driver: driverRef(1, 'Driver 1'),
        team: null,
        melody: null,
        car: null,
        laps: 5,
        time_ms: 21_000,
        best_lap_ms: 4_000,
        disqualified: false,
      },
    ],
  };
  const snapshot = (more: Partial<Snapshot>) =>
    ({ podium: null, heat_podium: null, meeting: plan, ...more }) as Snapshot;

  it('covers the views after a heat, and with the final result after the race', () => {
    expect(resultScreen(snapshot({ heat_podium: empty }))).toBe('heat');
    expect(resultScreen(snapshot({ podium: won }))).toBe('winner');
    expect(resultScreen(snapshot({ podium: won, meeting: null }))).toBe('winner');
  });

  it('shows the bracket between the duels of a tournament bracket', () => {
    const bracket = {
      ...plan,
      bracket: { rounds: 1, duels: [], unused_lane: null, unused_lane_off: false },
    };
    const between = { meeting: bracket, heat_podium: empty, state: 'between_runs' } as const;
    expect(resultScreen(snapshot(between))).toBe('bracket');
    expect(resultScreen(snapshot({ ...between, heat_podium: null, state: 'running' }))).toBeNull();
    expect(resultScreen(snapshot({ ...between, podium: won, state: 'over' }))).toBe('winner');
  });

  it('shows the plan of a race evening between its sections, and the day once closed', () => {
    const evening = {
      id: 1,
      name: 'Club night',
      status: 'under_way' as const,
      date: null,
      track: null,
      sections: [],
      current: 0,
      running: null,
    };
    const setup = { meeting: null, state: 'setup', evening } as const;
    expect(resultScreen(snapshot(setup))).toBe('evening');
    expect(resultScreen(snapshot({ ...setup, evening: undefined }))).toBeNull();
    const closed = { ...evening, status: 'done' as const, current: null };
    expect(resultScreen(snapshot({ ...setup, evening: closed }))).toBe('day');
    const aside = { ...closed, set_aside: true };
    expect(resultScreen(snapshot({ ...setup, evening: aside }))).toBeNull();
    expect(resultScreen(snapshot({ ...setup, evening: closed, state: 'running' }))).toBeNull();
    const lights: StartLights = {
      mode: 'f1',
      counting: true,
      step: 2,
      red: 2,
      green: false,
      yellow: false,
      ambers: 0,
      false_starts: [],
    };
    expect(resultScreen(snapshot({ ...setup, start_lights: lights }))).toBeNull();
    expect(resultScreen(snapshot({ ...setup, evening: closed, start_lights: lights }))).toBeNull();
    expect(resultScreen(snapshot({ ...setup, state: 'running' }))).toBeNull();
  });

  it('leaves the view as it is after a run that nobody drove', () => {
    expect(resultScreen(snapshot({ podium: empty, meeting: null, state: 'over' }))).toBeNull();
    expect(resultScreen(snapshot({ podium: empty, heat_podium: empty }))).toBeNull();
  });

  it('shows nothing while something is driven or counted down to', () => {
    expect(resultScreen(snapshot({}))).toBeNull();
    expect(resultScreen(null)).toBeNull();
  });
});

describe('between the groups of a qualifying', () => {
  const plan = {
    entrants: [entrant(1), entrant(2, 'Racers'), entrant(3)],
    runs: [
      {
        seats: [
          { lane: 1, driver: 1 },
          { lane: 0, driver: 2 },
        ],
        driven: true,
      },
      { seats: [{ lane: 0, driver: 3 }], driven: false },
    ],
    current_run: 1,
    shown_run: 0,
    standings: [2, 1, 3].map((driver) => ({
      driver,
      laps: driver === 3 ? 0 : 4,
      best_lap_ms: driver === 3 ? null : 4_000 + driver,
      lane: driver === 3 ? null : 0,
      finished: driver !== 3,
      laps_deducted: 0,
      disqualified: false,
    })),
  };

  it('shows the finish screen, not the bracket of the race to come', () => {
    const bracket = { rounds: 1, duels: [], unused_lane: null, unused_lane_off: false };
    const between = {
      podium: null,
      heat_podium: empty,
      state: 'between_runs',
      meeting: { ...meeting([], null, []), bracket },
      qualifying: { plan, lane: null },
    } as unknown as Snapshot;
    expect(resultScreen(between)).toBe('heat');
    expect(resultScreen({ ...between, meeting: null })).toBe('heat');
  });

  it('has the standings of those who drove, by best lap', () => {
    const { ranking, entries } = qualifyingSoFar(plan);
    expect(ranking).toBe('qualifying');
    expect(entries.map((e) => [e.position, e.team ?? e.driver?.name, e.best_lap_ms])).toEqual([
      [1, 'Racers', 4_002],
      [2, 'Driver 1', 4_001],
    ]);
  });
});

describe('roundSoFar', () => {
  it('lists the standings with teams by their name and nobody timed without a lap', () => {
    const { entries } = roundSoFar(
      meeting([heat('heats', [], true), heat('heats', [])], 1, [prelims]),
      0,
    );
    expect(entries.map((e) => [e.position, e.team ?? e.driver?.name, e.laps, e.time_ms])).toEqual([
      [1, 'Racers', 5, 21_000],
      [2, 'Driver 1', 4, 20_000],
      [3, 'Driver 3', 0, null],
    ]);
    expect(entries.every((e) => e.lane === null)).toBe(true);
    expect(roundSoFar(meeting([heat('heats', [], true)], 0, [prelims]), 0).ranking).toBe('race');
  });

  it('carries the metre laps added up, once entered', () => {
    const entered = {
      ...prelims,
      standings: prelims.standings.map((s, index) => (index === 0 ? { ...s, metre_laps: 47 } : s)),
    };
    const { entries } = roundSoFar(meeting([heat('heats', [], true)], 0, [entered]), 0);
    expect(entries.map((e) => e.metre_lap)).toEqual([47, undefined, undefined]);
  });

  it('is a consistency race when the standings carry a spread', () => {
    const consistency = { spread_ms: 49, laps: 6, rated: true, last_off_mean_ms: null };
    const spread = {
      ...prelims,
      standings: prelims.standings.map((s) => ({ ...s, consistency })),
    };
    expect(roundSoFar(meeting([heat('heats', [], true)], 0, [spread]), 0).ranking).toBe(
      'consistency',
    );
  });

  it('keeps to the round of the heat driven', () => {
    const final: Meeting['rounds'][number] = { round: 'final', standings: [standing(1, 0, 0)] };
    const heats = [heat('heats', [], true), heat('final', []), heat('final', [])];
    const plan = meeting(heats, 1, [prelims, final]);
    // The final is planned but not driven: the heats decided who is in it.
    expect(roundSoFar(plan, 0).entries).toHaveLength(3);
    expect(roundSoFar(plan, 1).entries.map((e) => e.driver?.id)).toEqual([1]);
  });
});

describe('who a display and the next heat show', () => {
  const plan = meeting(
    [
      heat(
        'heats',
        [
          [0, 1],
          [1, 2],
        ],
        true,
      ),
      heat('final', [
        [1, 3],
        [0, 2],
      ]),
    ],
    1,
    [prelims],
  );

  it('finds the drivers of the chosen lanes in the heat driven', () => {
    expect(ownDrivers(plan, 0, [1])).toEqual([2]);
    expect(ownDrivers(plan, 0, null)).toEqual([]);
  });

  it('names the next drivers in lane order, teams by their name', () => {
    expect(nextSeats(plan, []).map((seat) => [seat.lane, seat.name.first, seat.name.last])).toEqual(
      [
        [0, 'Racers', null],
        [1, 'Driver', '3'],
      ],
    );
    expect(nextSeats({ ...plan, current_heat: null }, [])).toEqual([]);
  });
});

describe('the gauges beside the next drivers', () => {
  const fuel = (percent: number) => ({ percent }) as Fuel;
  const tires = (percent: number, rain = false) =>
    ({ percent, rain, worn: false, changing_ms: null, changes: 0 }) as Tires;
  /** A plan whose next heat, the final, has these seats' fuel and tires,
   * as the snapshot carries them between heats. */
  const plan = (seats: Pick<Heat['seats'][number], 'fuel' | 'tires'>[]) =>
    meeting(
      [
        heat('heats', [[0, 1]], true),
        {
          round: 'final',
          seats: seats.map((gauges, lane) => ({ lane, driver: lane + 1, ...gauges })),
          driven: false,
        },
      ],
      1,
      [prelims],
    );

  it("gives each next driver the tires race control's heat plan shows", () => {
    const next = nextSeats(
      plan([
        { fuel: null, tires: tires(70) },
        { fuel: null, tires: tires(100) },
      ]),
      [],
    );
    expect(next.map((seat) => seat.tires?.percent)).toEqual([70, 100]);
    expect(nextGauges(next)).toEqual(['tires']);
  });

  it('shows the tank above the tires when the race has both', () => {
    const next = nextSeats(plan([{ fuel: fuel(80), tires: tires(60) }]), []);
    expect(nextGauges(next)).toEqual(['fuel', 'tires']);
    expect(nextGauges(nextSeats(plan([{ fuel: fuel(80) }]), []))).toEqual(['fuel']);
  });

  it('shows none without fuel or tires carried', () => {
    expect(nextGauges(nextSeats(plan([{ fuel: null }, { fuel: null }]), []))).toEqual([]);
    expect(nextGauges([])).toEqual([]);
  });
});

describe('the standings beside a heat', () => {
  const entries = (count: number) =>
    roundSoFar(
      {
        ...meeting([heat('heats', [], true)], 1, [
          {
            round: 'heats',
            standings: Array.from({ length: count }, (_, i) => standing(i + 1, 4, 20_000 + i)),
          },
        ]),
        entrants: Array.from({ length: count }, (_, i) => entrant(i + 1)),
      },
      0,
    ).entries;
  const places = (count: number, rows: number, own: number[] = []) => {
    const all = entries(count);
    const shown = rowsShown(all, rows, own);
    return all.filter((entry) => shown.has(entry)).map((entry) => entry.position);
  };

  it('leaves drivers out only when they do not fit, with a line to say so', () => {
    expect(places(5, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(places(6, 5)).toEqual([1, 2, 3, 4]);
  });

  it('keeps the drivers of the chosen lanes', () => {
    expect(places(20, 6, [12, 18])).toEqual([1, 2, 3, 12, 18]);
    expect(places(20, 6, [2])).toEqual([1, 2, 3, 4, 5]);
  });

  it('shares the height with the next heat', () => {
    for (let next = 1; next <= 8; next++) {
      for (let drivers = 1; drivers <= 20; drivers++) {
        const { rows, row, nextRow } = sideRows(drivers, next);
        expect(rows).toBeGreaterThanOrEqual(Math.min(drivers, 8));
        expect(row).toBeGreaterThanOrEqual(34);
        expect(rows * row + next * nextRow).toBeLessThanOrEqual(600);
      }
    }
  });
});
