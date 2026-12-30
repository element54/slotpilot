import { describe, expect, it } from 'vitest';
import { translate, type Translate } from '../i18n';
import type {
  Entrant,
  FieldEntry,
  Heat,
  Lane,
  Meeting,
  QualifyingPlan,
  Snapshot,
} from '../protocol';
import { driverRef } from '../testDrivers';
import { nextDrivers, planShown } from './nextDrivers';

const t: Translate = (key, params) => translate('en', key, params);

const names = ['Anna Berg', 'Bert Lange', 'Carl Otto', 'Dora Klein', 'Emil Roth'];
const entrant = (id: number, team: string | null = null): Entrant => ({
  driver: driverRef(id, names[id - 1]),
  car: id === 1 ? { id: 7, name: 'Porsche 917', photo: null, scale: null } : null,
  team:
    team === null
      ? null
      : { id: 3, name: team, short_name: 'TEA', spoken_name: null, melody: null },
  drivers: [],
});

/** A lane with driver `id`; `null`: nobody. */
const lane = (id: number | null, team: string | null = null) =>
  ({
    name: null,
    color: '#ff0000',
    ...(id === null ? { driver: null, car: null, team: null, drivers: [] } : entrant(id, team)),
  }) as unknown as Lane;

const everyone = { lane: null, length: { kind: 'laps', laps: 5 }, run: [] };

const setup = (lanes: Lane[], more: object): Snapshot =>
  ({
    kind: 'race',
    state: 'setup',
    track: { lanes },
    meeting: null,
    qualifying: everyone,
    standings: [],
    ...more,
  }) as unknown as Snapshot;

const waiting = (id: number): FieldEntry => ({ ...entrant(id), lane: null });

/** Lane (from 0) and first name of each, as the screen shows them. */
const seated = (seats: readonly { lane: number; name: { first: string } | null }[]) =>
  seats.map(({ lane, name }) => [lane, name?.first ?? null]);

const run = (...seats: [number, number][]) => ({
  driven: false,
  seats: seats.map(([lane, driver]) => ({ lane, driver })),
});

const byTurns = (runs: QualifyingPlan['runs'], on: number | null = null) => ({
  kind: 'qualifying',
  qualifying: {
    ...everyone,
    lane: on,
    plan: {
      entrants: [1, 2, 3, 4, 5].map((id) => entrant(id)),
      runs,
      current_run: null,
      shown_run: null,
      standings: [],
    },
  },
});

const heat = (round: Heat['round'], ...seats: [number, number][]): Heat => ({
  round,
  driven: false,
  seats: seats.map(([lane, driver]) => ({ lane, driver, fuel: null })),
});

const inHeats = (more: Partial<Meeting>) => ({
  meeting: {
    format: { format: 'rotation', rotation: 'sequential' },
    order: 'qualifying',
    qualifying_result: true,
    entrants: [3, 1, 2, 4].map((id) => entrant(id)),
    heats: [heat('heats', [1, 1], [0, 3]), heat('heats', [0, 2], [1, 4])],
    current_heat: null,
    shown_heat: null,
    standings: [],
    rounds: [],
    ...more,
  },
});

describe('nextDrivers in a practice', () => {
  it('names those on the lanes, with their cars, and leaves free lanes out', () => {
    const next = nextDrivers(setup([lane(1), lane(null), lane(2)], { kind: 'practice' }), [], t);
    expect(seated(next.seats)).toEqual([
      [0, 'Anna'],
      [2, 'Bert'],
    ]);
    expect(next.seats[0].car).toBe('Porsche 917');
    expect(next).toMatchObject({ title: null, later: null, waiting: [], order: null });
    expect(next.seats.every((seat) => seat.start === null)).toBe(true);
  });

  it('names those waiting for a lane', () => {
    const field = [{ ...entrant(1), lane: 0 }, waiting(2), waiting(3)];
    const next = nextDrivers(setup([lane(1)], { kind: 'practice' }), field, t);
    expect(next.waiting.map((name) => name.first)).toEqual(['Bert', 'Carl']);
  });

  it('shows every lane as free where nobody would drive', () => {
    const next = nextDrivers(setup([lane(null), lane(null)], { kind: 'practice' }), [], t);
    expect(seated(next.seats)).toEqual([
      [0, null],
      [1, null],
    ]);
  });

  it('names a team in place of its driver', () => {
    const next = nextDrivers(setup([lane(1, 'Racers')], { kind: 'practice' }), [], t);
    expect(seated(next.seats)).toEqual([[0, 'Racers']]);
  });
});

describe('nextDrivers in a qualifying', () => {
  it('names everyone where all have a lane, without a start order', () => {
    const kind = { kind: 'qualifying', qualifying: { ...everyone, run: [0, 1] } };
    const next = nextDrivers(setup([lane(1), lane(2)], kind), [], t);
    expect(seated(next.seats)).toEqual([
      [0, 'Anna'],
      [1, 'Bert'],
    ]);
    expect(next).toMatchObject({ title: null, later: null, order: null });
  });

  it('names the first group and the one after it', () => {
    const runs = [run([1, 2], [0, 1]), run([0, 3], [1, 4]), run([0, 5])];
    const next = nextDrivers(setup([lane(1), lane(2)], byTurns(runs)), [waiting(3)], t);
    expect(next.title).toBe('Group 1 of 3');
    expect(seated(next.seats)).toEqual([
      [0, 'Anna'],
      [1, 'Bert'],
    ]);
    expect(next.later?.title).toBe('Group 2');
    expect(seated(next.later!.seats)).toEqual([
      [0, 'Carl'],
      [1, 'Dora'],
    ]);
    // They take their turn, nobody waits without one.
    expect(next.waiting).toEqual([]);
    expect(next.order).toBeNull();
  });

  it('names one driver on the lane all drive on, and those after them', () => {
    const runs = [2, 1, 3, 4, 5].map((id) => run([1, id]));
    const next = nextDrivers(setup([lane(1), lane(2)], byTurns(runs, 1)), [], t);
    expect(next.title).toBe('One at a time: 1 of 5');
    expect(seated(next.seats)).toEqual([[1, 'Bert']]);
    expect(next.later?.title).toBe('Then');
    expect(next.later?.seats.map((seat) => seat.name?.first)).toEqual(['Anna', 'Carl', 'Dora']);
  });

  it('goes by the lanes where one at a time everybody has one', () => {
    const kind = { kind: 'qualifying', qualifying: { ...everyone, lane: 1, run: [0] } };
    const next = nextDrivers(setup([lane(1), lane(null), lane(2)], kind), [], t);
    expect(next.title).toBe('One at a time: 1 of 2');
    expect(seated(next.seats)).toEqual([[1, 'Anna']]);
    expect(seated(next.later!.seats)).toEqual([[1, 'Bert']]);
  });

  it('has nobody after the last', () => {
    const next = nextDrivers(setup([lane(1)], byTurns([run([0, 1])])), [], t);
    expect(next.later).toBeNull();
  });
});

describe('nextDrivers in a race', () => {
  it('says of a race of one run that all start together', () => {
    const next = nextDrivers(setup([lane(1), lane(2)], {}), [], t);
    expect(next.order).toBe('Start order: all start together, each on their own lane');
    expect(next.seats.map((seat) => seat.start)).toEqual([null, null]);
  });

  it('leaves those without a lane to the notice of the start button', () => {
    expect(nextDrivers(setup([lane(1)], {}), [waiting(2)], t).waiting).toEqual([]);
  });

  it('gives the start gaps of a pursuit race', () => {
    const pursuit_preview = [
      { lane: 0, gap_ms: 4_200, best_ms: 9_000 },
      { lane: 1, gap_ms: 0, best_ms: 10_000 },
    ];
    const next = nextDrivers(setup([lane(1), lane(2)], { pursuit_preview }), [], t);
    expect(next.order).toBe('Start order: by qualifying');
    expect(next.seats.map((seat) => seat.start)).toEqual(['+4.200', 'With the first green']);
    const together = { pursuit_preview, pursuit_without_qualifying: true };
    expect(nextDrivers(setup([lane(1), lane(2)], together), [], t).order).toBe(
      'Start order: all start together, each on their own lane',
    );
  });

  it('names the first heat with the start positions and what they go by', () => {
    const next = nextDrivers(setup([lane(3), lane(1)], inHeats({})), [], t);
    expect(next.title).toBe('Heat 1 of 2');
    expect(seated(next.seats)).toEqual([
      [0, 'Carl'],
      [1, 'Anna'],
    ]);
    expect(next.order).toBe('Start order: by qualifying');
    expect(next.seats.map((seat) => seat.start)).toEqual(['Start position 1', 'Start position 2']);
    expect(next.later).toBeNull();
  });

  it('gives the start positions also where they equal the lanes', () => {
    const heats = [heat('heats', [0, 1], [1, 2])];
    const same = { order: 'manual' as const, entrants: [entrant(1), entrant(2)], heats };
    const next = nextDrivers(setup([lane(1), lane(2)], inHeats(same)), [], t);
    expect(next.order).toBe('Start order: by hand');
    expect(next.seats.map(({ lane, start }) => [lane + 1, start])).toEqual([
      [1, 'Start position 1'],
      [2, 'Start position 2'],
    ]);
  });

  it('says that the list applies while there is no qualifying to go by', () => {
    const next = nextDrivers(setup([lane(1)], inHeats({ qualifying_result: false })), [], t);
    expect(next.order).toBe('No qualifying yet: the order of the list applies.');
  });

  it('names the duel next of a tournament bracket, also between two', () => {
    const heats = [
      { ...heat('bracket', [0, 3], [1, 4]), driven: true },
      heat('bracket', [0, 1], [1, 2]),
    ];
    const between = { state: 'between_runs', ...inHeats({ heats, current_heat: 1 }) };
    const next = nextDrivers(setup([lane(3), lane(4)], between), [], t);
    expect(next.title).toBe('Heat 2');
    expect(seated(next.seats)).toEqual([
      [0, 'Anna'],
      [1, 'Bert'],
    ]);
  });

  it('says that nobody is chosen for a race in heats', () => {
    const next = nextDrivers(setup([lane(null)], inHeats({ entrants: [], heats: [] })), [], t);
    expect(next).toMatchObject({ seats: [], title: 'No drivers chosen yet.', order: null });
  });
});

describe('planShown', () => {
  const steps = (count: number, next: number) =>
    Array.from({ length: count }, (_, index) => ({ index, next: index === next }));
  const shown = (count: number, next: number, rows: number) =>
    planShown(steps(count, next), rows).map((step) => step.index);

  it('shows a plan that fits whole', () => {
    expect(shown(3, 1, 4)).toEqual([0, 1, 2]);
  });

  it('keeps the section next in a long one, with the one before it', () => {
    expect(shown(9, 5, 4)).toEqual([4, 5, 6, 7]);
    expect(shown(9, 0, 4)).toEqual([0, 1, 2, 3]);
    expect(shown(9, 8, 4)).toEqual([5, 6, 7, 8]);
    expect(shown(9, -1, 4)).toEqual([5, 6, 7, 8]);
  });
});
