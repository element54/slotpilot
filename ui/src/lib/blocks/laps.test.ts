import { describe, expect, it } from 'vitest';
import { lapCount } from './laps';
import { snapshot, standing } from './testing';

const race = snapshot({ standings: [standing(1, 12), standing(0, 11)] });

describe('the block laps', () => {
  it("counts the leader's laps of the laps to drive", () => {
    expect(lapCount(race, {})).toEqual({ caption: 'view.lap', laps: 12, total: 40 });
  });

  it('counts the laps to go when set so', () => {
    expect(lapCount(race, { to_go: true })).toEqual({
      caption: 'blocks.laps.to_go_caption',
      laps: 28,
      total: null,
    });
  });

  it('counts the laps driven without laps to drive, also when set to laps to go', () => {
    const timed = snapshot({
      mode: { kind: 'time', duration_ms: 60_000 },
      standings: [standing(0, 7), standing(1, 9)],
    });
    expect(lapCount(timed, { to_go: true })).toEqual({ caption: 'view.lap', laps: 9, total: null });
    const practice = snapshot({ kind: 'practice', standings: [] });
    expect(lapCount(practice, {})).toEqual({ caption: 'view.lap', laps: 0, total: null });
  });

  it('leaves out the caption when switched off', () => {
    expect(lapCount(race, { caption: false }).caption).toBeNull();
    expect(lapCount(race, { caption: false, to_go: true }).caption).toBeNull();
  });
});
