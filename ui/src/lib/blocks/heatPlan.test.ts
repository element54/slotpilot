import { describe, expect, it } from 'vitest';
import type { Meeting } from '../protocol';
import { plannedHeats, seatColumns } from './heatPlan';

const driver = (id: number, first_name: string) => ({
  driver: { id, first_name, last_name: null, name: first_name },
  car: null,
  team: null,
  drivers: [],
});

const meeting = {
  current_heat: 1,
  shown_heat: 1,
  entrants: [driver(1, 'Ada'), driver(2, 'Bo'), driver(3, 'Cy')],
  heats: [
    {
      driven: true,
      round: 'heats',
      seats: [
        { lane: 0, driver: 1, fuel: null },
        { lane: 1, driver: 2, fuel: null },
      ],
    },
    {
      driven: false,
      round: 'heats',
      seats: [
        { lane: 0, driver: 3, fuel: null },
        { lane: 1, driver: 9, fuel: null },
      ],
    },
    { driven: false, round: 'final', seats: [{ lane: 0, driver: 2, fuel: null }] },
  ],
} as unknown as Meeting;

describe('the block heat-plan', () => {
  it('has the heats with their titles, where they stand and their drivers', () => {
    const heats = plannedHeats(meeting, 'running', {});
    expect(heats.map((heat) => [heat.index, heat.status])).toEqual([
      [0, 'driven'],
      [1, 'driving'],
      [2, 'planned'],
    ]);
    expect(heats[1].title).toEqual({ key: 'meeting.heat', params: { number: 2 } });
    expect(heats[2].title).toEqual({ key: 'meeting.final', params: {} });
    expect(heats[1].seats).toEqual([
      { lane: 0, name: 'Cy' },
      { lane: 1, name: '–' },
    ]);
    expect(plannedHeats(meeting, 'between_runs', {})[1].status).toBe('next');
  });

  it('leaves out the heats driven when wished', () => {
    expect(plannedHeats(meeting, 'running', { driven: false }).map((heat) => heat.index)).toEqual([
      1, 2,
    ]);
  });

  it('has none outside a race in heats', () => {
    expect(plannedHeats(null, 'running', {})).toEqual([]);
  });

  it('has as many seat columns as the fullest heat', () => {
    expect(seatColumns(plannedHeats(meeting, 'running', {}))).toBe(2);
    expect(seatColumns([])).toBe(1);
  });
});
