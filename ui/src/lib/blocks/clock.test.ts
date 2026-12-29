import { describe, expect, it } from 'vitest';
import { clockFace, clockSettings } from './clock';
import { snapshot, standing } from './testing';

describe('the block clock', () => {
  it('counts down a time race, with the bar of the time done', () => {
    const face = clockFace(
      snapshot({ mode: { kind: 'time', duration_ms: 120_000 }, elapsed_ms: 30_000 }),
      {},
    );
    expect(face).toEqual({
      caption: 'view.remaining',
      text: '01:30',
      progress: 0.25,
      weather: true,
    });
  });

  it('shows the race clock that ran on since the snapshot', () => {
    const timed = snapshot({ mode: { kind: 'time', duration_ms: 120_000 }, elapsed_ms: 29_980 });
    expect(clockFace(timed, {}, 30_000)).toMatchObject({ text: '01:30', progress: 0.25 });
    expect(clockFace(snapshot({ elapsed_ms: 65_390 }), {}, 65_400).text).toBe('01:05.4');
  });

  it('counts the time so far in a race over laps, the bar by the leader', () => {
    const face = clockFace(
      snapshot({ elapsed_ms: 65_400, standings: [standing(0, 10), standing(1, 9)] }),
      {},
    );
    expect(face.caption).toBe('view.elapsed');
    expect(face.text).toBe('01:05.4');
    expect(face.progress).toBe(0.25);
  });

  it('leaves out the caption, the bar and the weather when switched off', () => {
    const face = clockFace(snapshot({ mode: { kind: 'time', duration_ms: 60_000 } }), {
      caption: false,
      progress: false,
      weather: false,
    });
    expect(face.caption).toBeNull();
    expect(face.progress).toBeNull();
    expect(face.weather).toBe(false);
  });

  it('has all on by default', () => {
    expect(clockSettings.map((field) => [field.key, 'default' in field && field.default])).toEqual([
      ['caption', true],
      ['progress', true],
      ['weather', true],
    ]);
  });
});
