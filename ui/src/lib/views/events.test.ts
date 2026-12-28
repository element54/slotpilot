import { describe, expect, it } from 'vitest';
import { appendLog, eventLane, isForLanes, startsAnew, type LogEntry } from './events';

describe('eventLane', () => {
  it('is the lane of events about one driver', () => {
    expect(eventLane({ kind: 'fastest_lap', lane: 2, time_ms: 5_000 })).toBe(2);
    expect(eventLane({ kind: 'finished', lane: 1, position: 1 })).toBe(1);
  });

  it('is none for events about the race', () => {
    expect(eventLane({ kind: 'race_started' })).toBeNull();
    expect(eventLane({ kind: 'race_over', winner: 3 })).toBeNull();
  });
});

describe('isForLanes', () => {
  it('keeps events of the chosen lanes and of the race', () => {
    const lanes = [0, 2];
    expect(isForLanes({ kind: 'lead_change', lane: 2 }, lanes)).toBe(true);
    expect(isForLanes({ kind: 'lead_change', lane: 1 }, lanes)).toBe(false);
    expect(isForLanes({ kind: 'race_paused' }, lanes)).toBe(true);
    expect(isForLanes({ kind: 'race_over', winner: 1 }, lanes)).toBe(true);
  });

  it('keeps a chaos button that several lanes share for each of them', () => {
    const shared = { kind: 'chaos_called' as const, lane: 0, lanes: [0, 2] };
    expect(isForLanes(shared, [0])).toBe(true);
    expect(isForLanes(shared, [2])).toBe(true);
    expect(isForLanes(shared, [1])).toBe(false);
    expect(isForLanes(shared, null)).toBe(true);
  });

  it('keeps every event when all lanes are shown', () => {
    expect(isForLanes({ kind: 'final_lap', lane: 7 }, null)).toBe(true);
  });
});

describe('startsAnew', () => {
  it('is true for a start or restart', () => {
    expect(startsAnew({ kind: 'race_started' })).toBe(true);
    expect(startsAnew({ kind: 'race_restarted' })).toBe(true);
    expect(startsAnew({ kind: 'race_paused' })).toBe(false);
    expect(startsAnew({ kind: 'lead_change', lane: 0 })).toBe(false);
  });
});

describe('appendLog', () => {
  const entry = (id: number): LogEntry => ({ id, at_ms: id * 1_000, text: `event ${id}` });

  it('puts the newest entry first', () => {
    expect(appendLog([entry(1)], [entry(2), entry(3)], 10).map((e) => e.id)).toEqual([3, 2, 1]);
  });

  it('keeps at most the given number of entries', () => {
    expect(appendLog([entry(2), entry(1)], [entry(3)], 2).map((e) => e.id)).toEqual([3, 2]);
  });
});
