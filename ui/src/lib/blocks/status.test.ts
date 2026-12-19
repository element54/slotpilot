import { describe, expect, it } from 'vitest';
import { raceStatus, stateTone } from './status';
import { snapshot, standing } from './testing';

describe('the block status', () => {
  it("shows the race's state as the head of the TV big screen does", () => {
    expect(raceStatus(snapshot({ state: 'setup' }))).toEqual({
      key: 'status.setup',
      tone: 'plain',
    });
    expect(raceStatus(snapshot())).toEqual({ key: 'status.running', tone: 'running' });
    expect(raceStatus(snapshot({ state: 'paused' }))).toEqual({
      key: 'status.paused',
      tone: 'paused',
    });
    expect(raceStatus(snapshot({ state: 'between_runs' }))).toEqual({
      key: 'status.between_runs',
      tone: 'plain',
    });
    expect(stateTone('running')).toBe('running');
    expect(stateTone('paused')).toBe('paused');
    expect(stateTone('over')).toBe('plain');
  });

  it('shows a chaos switch that holds the race', () => {
    expect(raceStatus(snapshot({ state: 'paused', chaos_switches: [1] }))).toEqual({
      key: 'chaos_view.switch_on',
      tone: 'paused',
    });
    // While the race runs, the switch holds nothing yet.
    expect(raceStatus(snapshot({ chaos_switches: [null] })).key).toBe('status.running');
  });

  it('shows the finish once the first driver has it, and the end', () => {
    const finishing = snapshot({
      standings: [standing(0, 40, { finished: true }), standing(1, 39)],
    });
    expect(raceStatus(finishing)).toEqual({ key: 'blocks.status.finishing', tone: 'finish' });
    const disqualified = snapshot({
      standings: [standing(0, 40, { finished: true, disqualified: true })],
    });
    expect(raceStatus(disqualified).key).toBe('status.running');
    const practice = snapshot({
      kind: 'practice',
      standings: [standing(0, 4, { finished: true })],
    });
    expect(raceStatus(practice).key).toBe('status.running');
    expect(raceStatus(snapshot({ state: 'over' }))).toEqual({ key: 'status.over', tone: 'finish' });
  });
});
