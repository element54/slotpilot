import { describe, expect, it } from 'vitest';
import type { RaceResult } from './api';
import {
  bracketColumns,
  currentDuel,
  liveBracket,
  placeText,
  roundTitle,
  savedBracket,
} from './bracket';
import type { Heat, Meeting } from './protocol';

type LiveDuel = NonNullable<Meeting['bracket']>['duels'][number];

const entrant = (driver: number, seed: number, laps = 0, time_ms = 0) =>
  ({ kind: 'entrant', driver, seed, laps, time_ms, disqualified: false }) as const;

const heat = (driven: boolean): Heat => ({ round: 'bracket', seats: [], driven });

/** Drivers 1–3: 1 has a bye, 2 v 3 is driven in heats 0 and 1, the final
 * (heats 2 and 3) is next. */
const meeting = (current: number | null, driven: number): Meeting => {
  const duels: LiveDuel[] = [
    { round: 0, third_place: false, sides: [entrant(1, 1), { kind: 'bye' }], heats: [], winner: 0 },
    {
      round: 0,
      third_place: false,
      sides: [entrant(2, 2, 2, 7_000), entrant(3, 3, 2, 6_500)],
      heats: [0, 1],
      winner: 1,
    },
    {
      round: 1,
      third_place: false,
      sides: [entrant(1, 1), entrant(3, 3)],
      heats: [2, 3],
      winner: null,
    },
    {
      round: 1,
      third_place: true,
      sides: [{ kind: 'open' }, entrant(2, 2)],
      heats: [],
      winner: null,
    },
  ];
  return {
    format: { format: 'bracket' },
    order: 'manual',
    qualifying_result: false,
    entrants: [],
    heats: [0, 1, 2, 3].map((index) => heat(index < driven)),
    current_heat: current,
    shown_heat: null,
    standings: [],
    rounds: [],
    bracket: { rounds: 2, duels, unused_lane: 2, unused_lane_off: true },
  };
};

const name = (driver: number) => `Driver ${driver}`;

describe('roundTitle', () => {
  it('names the last rounds and numbers the others', () => {
    expect(roundTitle(3, 4).key).toBe('bracket.final');
    expect(roundTitle(2, 4).key).toBe('bracket.semi_final');
    expect(roundTitle(1, 4).key).toBe('bracket.quarter_final');
    expect(roundTitle(0, 4)).toEqual({ key: 'bracket.round', params: { number: 1 } });
  });
});

describe('liveBracket', () => {
  it('is null without a bracket', () => {
    expect(liveBracket({ ...meeting(null, 0), bracket: undefined }, 'setup', name)).toBeNull();
  });

  it('tells the duels apart by where their runs stand', () => {
    const live = liveBracket(meeting(2, 2), 'between_runs', name)!;
    expect(live.unusedLane).toBe(2);
    expect(live.unusedLaneOff).toBe(true);
    expect(live.duels.map((duel) => duel.status)).toEqual(['walkover', 'driven', 'next', 'open']);
    expect(live.duels[2].run).toBe(1);
    expect(currentDuel(live.duels)?.index).toBe(2);
    const [, second] = live.duels[1].sides;
    expect(second).toMatchObject({ name: 'Driver 3', won: true, laps: 2, timeMs: 6_500 });
    // Sides of a duel not started yet show no laps.
    expect(live.duels[2].sides[0]).toMatchObject({ laps: null, timeMs: null, won: false });
  });

  it('counts the run under way', () => {
    const live = liveBracket(meeting(3, 3), 'running', name)!;
    expect(live.duels[2]).toMatchObject({ status: 'driving', run: 2 });
  });

  it('puts the match for third place under the final', () => {
    const live = liveBracket(meeting(0, 0), 'setup', name)!;
    const columns = bracketColumns(live.rounds, live.duels);
    expect(columns.map((column) => column.duels.map((duel) => duel.index))).toEqual([
      [0, 1],
      [2, 3],
    ]);
    expect(columns[1].title.key).toBe('bracket.final');
  });
});

describe('savedBracket', () => {
  it('reads the saved duels, rounds and heats counted from 1', () => {
    const result: Pick<RaceResult, 'bracket'> = {
      bracket: {
        rounds: 1,
        duels: [
          {
            round: 1,
            sides: [
              { kind: 'entrant', driver: 7, seed: 1, laps: 9, time_s: 30.5 },
              { kind: 'entrant', driver: 8, seed: 2, laps: 8, time_s: 31, disqualified: true },
            ],
            heats: [1, 2],
            winner: 0,
          },
        ],
      },
    };
    const saved = savedBracket(result, name)!;
    expect(saved.duels[0]).toMatchObject({ round: 0, status: 'driven', thirdPlace: false });
    expect(saved.duels[0].sides).toEqual([
      {
        kind: 'entrant',
        driver: 7,
        name: 'Driver 7',
        seed: 1,
        laps: 9,
        timeMs: 30_500,
        disqualified: false,
        won: true,
      },
      {
        kind: 'entrant',
        driver: 8,
        name: 'Driver 8',
        seed: 2,
        laps: 8,
        timeMs: 31_000,
        disqualified: true,
        won: false,
      },
    ]);
    expect(savedBracket({}, name)).toBeNull();
  });
});

describe('placeText', () => {
  it('writes a shared place as a range', () => {
    expect(placeText(3)).toBe('3');
    expect(placeText(5, 8)).toBe('5–8');
    expect(placeText(2, 2)).toBe('2');
  });
});
