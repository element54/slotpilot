import { describe, expect, it } from 'vitest';
import type { Clip } from '../speech';
import type { Announcement } from '../protocol';
import { sayKinds } from './say';
import {
  defaultTones,
  eventClip,
  eventTone,
  formatTones,
  isToneKind,
  parseTones,
  toggleTone,
  toneKinds,
  toneOf,
  type Tone,
} from './signals';

describe('toneOf', () => {
  it('gives best laps, the final lap, the finish and warnings a tone', () => {
    expect(toneOf.personal_best).toBe('best');
    expect(toneOf.fastest_lap).toBe('fastest');
    expect(toneOf.final_lap).toBe('bell');
    expect(toneOf.race_over).toBe('fanfare');
    expect(toneOf.meeting_over).toBe('fanfare');
    expect(toneOf.lap_completed).toBe('click');
    for (const kind of [
      'fuel_low',
      'fuel_empty',
      'chaos_called',
      'race_paused',
      'connection_lost',
      'false_start',
    ] as const) {
      expect(toneOf[kind]).toBe('warning');
    }
  });

  it('maps every kind that can be announced, some to no tone', () => {
    expect(Object.keys(toneOf).sort()).toEqual([...sayKinds].sort());
    expect(toneOf.race_resumed).toBeNull();
  });
});

describe('tone choice', () => {
  it('offers the start lights, then the kinds with a tone in the order of the announcements', () => {
    const order = sayKinds.filter((kind) => toneKinds.includes(kind as never));
    expect(toneKinds).toEqual(['start_lights', ...order]);
    expect(toneKinds).not.toContain('race_resumed');
  });

  it('knows which race events have a tone', () => {
    expect(isToneKind('race_resumed')).toBe(false);
    expect(isToneKind('fuel_low')).toBe(true);
  });

  it('plays every tone but the click of each lap by default, the start lights too', () => {
    expect(defaultTones).toContain('start_lights');
    expect(defaultTones).not.toContain('lap_completed');
    expect(defaultTones).toHaveLength(toneKinds.length - 1);
    expect(parseTones('start_lights')).toEqual(['start_lights']);
    expect(parseTones(null)).toEqual(defaultTones);
  });

  it('reads known kinds with a tone in list order and ignores the rest', () => {
    expect(parseTones('fuel_low, final_lap,race_resumed,bogus,final_lap')).toEqual([
      'final_lap',
      'fuel_low',
    ]);
  });

  it('means no tone at all when empty', () => {
    expect(parseTones('')).toEqual([]);
    expect(formatTones([])).toBe('');
  });

  it('leaves the defaults out of a link and reads back the rest', () => {
    expect(formatTones([...defaultTones].reverse())).toBeNull();
    const tones = toggleTone(defaultTones, 'lap_completed');
    expect(tones).toContain('lap_completed');
    expect(parseTones(formatTones(tones))).toEqual(tones);
  });

  it('switches a kind on and off', () => {
    expect(toggleTone(['fuel_low'], 'final_lap')).toEqual(['final_lap', 'fuel_low']);
    expect(toggleTone(['final_lap', 'fuel_low'], 'final_lap')).toEqual(['fuel_low']);
  });
});

describe('eventTone', () => {
  it('is the tone of a chosen kind, else none', () => {
    const best: Announcement = { kind: 'fastest_lap', lane: 0, time_ms: 4_000 };
    expect(eventTone(best, ['fastest_lap'])).toBe('fastest');
    expect(eventTone(best, [])).toBeNull();
    expect(eventTone({ kind: 'race_resumed' }, [...defaultTones])).toBeNull();
  });
});

describe('eventClip', () => {
  /** Clips that log when they play and end at once. */
  function recorder() {
    const log: string[] = [];
    const clip = (name: string): Clip => ({
      play: async () => {
        log.push(name);
      },
      stop: () => log.push(`stop ${name}`),
    });
    return {
      log,
      make: {
        tone: (tone: Tone) => clip(`tone ${tone}`),
        speech: (event: Announcement) => clip(`say ${event.kind}`),
      },
    };
  }
  const final: Announcement = { kind: 'final_lap', lane: 1 };

  it('plays the tone first, then the speech', async () => {
    const { log, make } = recorder();
    await eventClip(final, { say: ['final_lap'], tones: ['final_lap'] }, make)?.play();
    expect(log).toEqual(['tone bell', 'say final_lap']);
  });

  it('hands the event to the tone, so a winner may get a melody instead', async () => {
    const { log, make } = recorder();
    const over: Announcement = { kind: 'race_over', winner: 0 };
    const tone = (tone: Tone, event: Announcement) => make.tone(`${tone} of ${event.kind}` as Tone);
    await eventClip(over, { say: [], tones: ['race_over'] }, { ...make, tone })?.play();
    expect(log).toEqual(['tone fanfare of race_over']);
  });

  it('plays only what is switched on', async () => {
    const { log, make } = recorder();
    await eventClip(final, { say: [], tones: ['final_lap'] }, make)?.play();
    await eventClip(final, { say: ['final_lap'], tones: [] }, make)?.play();
    expect(log).toEqual(['tone bell', 'say final_lap']);
    expect(eventClip(final, { say: [], tones: [] }, make)).toBeNull();
  });

  it('plays nothing for an event with nothing to say and no tone', () => {
    const { make } = recorder();
    const silent = { ...make, speech: () => null };
    expect(eventClip(final, { say: ['final_lap'], tones: [] }, silent)).toBeNull();
  });

  it('stops tone and speech together', () => {
    const { log, make } = recorder();
    eventClip(final, { say: ['final_lap'], tones: ['final_lap'] }, make)?.stop();
    expect(log).toEqual(['stop tone bell', 'stop say final_lap']);
  });

  it('does not play the speech once stopped during the tone', async () => {
    const log: string[] = [];
    let endTone = () => {};
    const make = {
      tone: (): Clip => ({
        play: () => {
          log.push('tone');
          return new Promise<void>((resolve) => (endTone = resolve));
        },
        stop: () => endTone(),
      }),
      speech: (): Clip => ({
        play: async () => {
          log.push('say');
        },
        stop: () => {},
      }),
    };
    const clip = eventClip(final, { say: ['final_lap'], tones: ['final_lap'] }, make);
    const played = clip?.play();
    clip?.stop();
    await played;
    expect(log).toEqual(['tone']);
  });

  it('gives way with the speech not begun, but plays its tone to the end', async () => {
    const log: string[] = [];
    let endTone = () => {};
    let endSpeech = () => {};
    const make = {
      tone: (): Clip => ({
        play: () => new Promise<void>((resolve) => (endTone = resolve)),
        stop: () => log.push('stop tone'),
      }),
      speech: (): Clip => ({
        load: async () => void log.push('load'),
        play: () => new Promise<void>((resolve) => (endSpeech = resolve)),
        stop: () => log.push('stop speech'),
        giveWay: () => {
          log.push('give way');
          endSpeech();
        },
      }),
    };
    const clip = eventClip(final, { say: ['final_lap'], tones: ['final_lap'] }, make);
    const played = clip?.play();
    await clip?.load?.();
    endTone();
    await Promise.resolve();
    await Promise.resolve();
    clip?.giveWay?.();
    await played;
    expect(log).toEqual(['load', 'give way']);
  });
});
