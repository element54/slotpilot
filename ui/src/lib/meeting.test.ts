import { describe, expect, it } from 'vitest';
import {
  addEntrant,
  availableDrivers,
  entrantInputs,
  entrantOf,
  heatStatus,
  heatLabel,
  heatTitle,
  moveEntrant,
  removeEntrant,
  setCar,
} from './meeting';
import { translate } from './i18n';
import type { Entrant, Heat, Meeting } from './protocol';

const entrant = (id: number, car: number | null = null): Entrant => ({
  driver: { id, name: `Driver ${id}`, short_name: 'DRV', spoken_name: null, photo: null },
  car: car === null ? null : { id: car, name: `Car ${car}`, scale: null },
});

const heat = (round: Heat['round'], driven = false): Heat => ({ round, seats: [], driven });

function meeting(heats: Heat[], current: number | null): Meeting {
  return {
    format: { format: 'rotation', rotation: 'sequential' },
    order: 'manual',
    qualifying_result: false,
    entrants: [entrant(1), entrant(2, 7)],
    heats,
    current_heat: current,
    standings: [],
    rounds: [],
  };
}

describe('entrant lists', () => {
  const list = [
    { driver: 1, car: null },
    { driver: 2, car: 7 },
    { driver: 3, car: null },
  ];

  it('turns entrants into ids', () => {
    expect(entrantInputs([entrant(1), entrant(2, 7)])).toEqual(list.slice(0, 2));
  });

  it('adds a driver once, at the end', () => {
    expect(addEntrant(list, { driver: 4, car: 9 })).toEqual([...list, { driver: 4, car: 9 }]);
    expect(addEntrant(list, { driver: 2, car: 9 })).toEqual(list);
  });

  it('removes a driver', () => {
    expect(removeEntrant(list, 2)).toEqual([list[0], list[2]]);
    expect(removeEntrant(list, 9)).toEqual(list);
  });

  it('moves a driver up or down, within the list', () => {
    expect(moveEntrant(list, 1, -1).map((e) => e.driver)).toEqual([2, 1, 3]);
    expect(moveEntrant(list, 1, 1).map((e) => e.driver)).toEqual([1, 3, 2]);
    expect(moveEntrant(list, 0, -1)).toEqual(list);
    expect(moveEntrant(list, 2, 1)).toEqual(list);
  });

  it('changes the car of a driver', () => {
    expect(setCar(list, 1, 5)[0]).toEqual({ driver: 1, car: 5 });
    expect(setCar(list, 2, null)[1]).toEqual({ driver: 2, car: null });
  });

  it('offers only drivers not chosen yet', () => {
    const drivers = [{ id: 1 }, { id: 4 }, { id: 3 }];
    expect(availableDrivers(drivers, list)).toEqual([{ id: 4 }]);
  });
});

describe('heats', () => {
  const heats = [heat('heats', true), heat('heats'), heat('final'), heat('final')];

  it('counts heats within their round', () => {
    expect(heatTitle(heats, 1)).toEqual({ key: 'meeting.heat', params: { number: 2 } });
    expect(heatTitle(heats, 3)).toEqual({ key: 'meeting.final_number', params: { number: 2 } });
    expect(heatTitle([heat('heats'), heat('final')], 1)).toEqual({
      key: 'meeting.final',
      params: {},
    });
  });

  it('labels the heat for the race views', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('de', key, params);
    const plan = [heat('heats', true), heat('heats'), heat('heats'), heat('final')];
    expect(heatLabel(meeting(plan, 1), 'running', t)).toBe('Lauf 2 von 3');
    expect(heatLabel(meeting(plan, 1), 'paused', t)).toBe('Lauf 2 von 3');
    expect(heatLabel(meeting(plan, 1), 'between_runs', t)).toBe('Als Nächstes: Lauf 2 von 3');
    expect(heatLabel(meeting(plan, 3), 'running', t)).toBe('Finale');
    expect(heatLabel(meeting(plan, null), 'over', t)).toBeNull();
    expect(heatLabel(meeting(plan, null), 'setup', t)).toBeNull();
    expect(heatLabel(null, 'running', t)).toBeNull();
  });

  it('tells which heat is driven, under way or next', () => {
    const plan = meeting(heats, 1);
    expect(heatStatus(plan, 0, 'between_runs')).toBe('driven');
    expect(heatStatus(plan, 1, 'between_runs')).toBe('next');
    expect(heatStatus(plan, 1, 'running')).toBe('driving');
    expect(heatStatus(plan, 1, 'paused')).toBe('driving');
    expect(heatStatus(plan, 2, 'running')).toBe('planned');
    expect(heatStatus(meeting(heats, null), 1, 'over')).toBe('planned');
  });

  it('finds the entrant of a driver', () => {
    const plan = meeting(heats, 1);
    expect(entrantOf(plan, 2)?.car?.name).toBe('Car 7');
    expect(entrantOf(plan, 9)).toBeUndefined();
  });
});
