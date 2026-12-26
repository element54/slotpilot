import { describe, expect, it } from 'vitest';
import {
  defaultSay,
  formatSay,
  parseSay,
  sayKinds,
  spokenKinds,
  toggleSay,
  type SayKind,
} from './say';

describe('say', () => {
  it('announces everything but every lap time by default', () => {
    expect(defaultSay).not.toContain('lap_completed');
    expect(defaultSay).toHaveLength(sayKinds.length - 1);
    expect(parseSay(null)).toEqual(defaultSay);
  });

  it('reads known kinds in list order and ignores the rest', () => {
    expect(parseSay('finished, race_started,bogus,race_started')).toEqual([
      'race_started',
      'finished',
    ]);
  });

  it('means no announcement at all when empty', () => {
    expect(parseSay('')).toEqual([]);
    expect(formatSay([])).toBe('');
  });

  it('leaves the defaults out of a link and reads back the rest', () => {
    expect(formatSay([...defaultSay].reverse())).toBeNull();
    const say = toggleSay(defaultSay, 'lap_completed');
    expect(say).toContain('lap_completed');
    expect(parseSay(formatSay(say))).toEqual(say);
  });

  it('holds only announcements, not the tones of the start lights', () => {
    expect(sayKinds).not.toContain('start_lights');
    expect(parseSay('start_lights')).toEqual([]);
  });

  it('switches a kind on and off', () => {
    expect(toggleSay(['time_up'], 'race_started')).toEqual(['race_started', 'time_up']);
    expect(toggleSay(['race_started', 'time_up'], 'race_started')).toEqual(['time_up']);
  });
});

describe('spokenKinds', () => {
  const speech = {
    speak: true,
    entries: [],
    fallback_after_s: 3,
    output: 'auto' as const,
    muted: ['fastest_lap'],
    short: [],
    prepare: true,
    voices: {},
  };

  it('leaves out what the service mutes', () => {
    const say: SayKind[] = ['race_started', 'fastest_lap'];
    expect(spokenKinds(say, speech)).toEqual(['race_started']);
  });

  it('keeps nothing while speech is off', () => {
    const say: SayKind[] = ['race_started'];
    expect(spokenKinds(say, { ...speech, output: 'off' as const })).toEqual([]);
  });

  it("keeps the display's choice before the service said anything", () => {
    expect(spokenKinds(['fastest_lap'], null)).toEqual(['fastest_lap']);
  });
});
