import { describe, expect, it } from 'vitest';
import type { Meeting } from '../protocol';
import { bracketOf } from './bracket';

const entrant = (id: number, name: string) => ({
  driver: { id, first_name: name, last_name: null, name },
  car: null,
  team: null,
  drivers: [],
});

describe('the block bracket', () => {
  it('has the columns of the bracket, the drivers by their names', () => {
    const meeting = {
      current_heat: 0,
      entrants: [entrant(1, 'Ada'), entrant(2, 'Bo')],
      heats: [{ driven: false, round: 'final', seats: [] }],
      bracket: {
        rounds: 1,
        unused_lane: null,
        unused_lane_off: false,
        duels: [
          {
            round: 0,
            third_place: false,
            heats: [0],
            winner: null,
            sides: [
              { kind: 'entrant', driver: 1, seed: 1, laps: 0, time_ms: 0, disqualified: false },
              { kind: 'entrant', driver: 2, seed: 2, laps: 0, time_ms: 0, disqualified: false },
            ],
          },
        ],
      },
    } as unknown as Meeting;
    const columns = bracketOf({ meeting, state: 'setup' })!;
    expect(columns).toHaveLength(1);
    const names = columns[0].duels[0].sides.map((side) =>
      side.kind === 'entrant' ? side.name : null,
    );
    expect(names).toEqual(['Ada', 'Bo']);
  });

  it('is none without a bracket', () => {
    expect(bracketOf({ meeting: null, state: 'setup' })).toBeNull();
    expect(bracketOf({ meeting: { heats: [] } as unknown as Meeting, state: 'setup' })).toBeNull();
  });
});
