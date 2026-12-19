import { describe, expect, it } from 'vitest';
import type { StartLights } from '../protocol';
import { startLightsShown } from './startLights';
import { lane, snapshot, standing } from './testing';

const lights = (change: Partial<StartLights> = {}): StartLights =>
  ({
    mode: 'f1',
    counting: false,
    green: false,
    yellow: false,
    red: 0,
    ambers: 0,
    step: 0,
    false_starts: [],
    ...change,
  }) as StartLights;

describe('the block start lights', () => {
  it("marks the lanes shown that have a mark, in the display's order", () => {
    const source = snapshot({
      start_lights: lights({ false_starts: [2, 0] }),
      track: {
        ...snapshot().track,
        lanes: [lane(), lane(), lane(), lane('#000', { green_in_ms: 3_000 })],
      },
    });
    const shown = startLightsShown(source, [3, 2, 1], {});
    expect(shown.marks.map((mark) => mark.lane)).toEqual([3, 2]);
    expect(shown.marks[1].start.falseStart).toBe(true);
    expect(shown.marks[0].start.greenInMs).toBe(3_000);
    expect(shown.dark).toBe(true);
  });

  it('shows the reaction of a driver for a while', () => {
    const source = snapshot({
      elapsed_ms: 1_000,
      standings: [standing(0, 0, { reaction_ms: 250, reaction_at_ms: 500, best_reaction: true })],
    });
    expect(startLightsShown(source, [0, 1], {}).marks).toEqual([
      { lane: 0, start: { falseStart: false, greenInMs: null, reaction: { ms: 250, best: true } } },
    ]);
  });

  it('has no marks and no dark lights when switched off', () => {
    const source = snapshot({ start_lights: lights({ false_starts: [0] }) });
    expect(startLightsShown(source, [0], { marks: false, dark: false })).toEqual({
      dark: false,
      marks: [],
    });
  });
});
