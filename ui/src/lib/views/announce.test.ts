import { describe, expect, it } from 'vitest';
import { translate } from '../i18n';
import type { Announcement, Podium, SpeechSettings } from '../protocol';
import type { Clip } from '../speech';
import type { Saying } from '../speechEntries';
import { driverRef } from '../testDrivers';
import { eventSound, heardEvents, type ViewSoundMakers, type ViewSoundSetup } from './announce';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

/** A clip that tells what made it. */
const clip = (made: string): Clip & { made: string } => ({
  made,
  play: async () => {},
  stop: () => {},
});

/** `speaks`: whether somebody can speak on the display. */
const makers = (speaks = true, said: Saying[] = []): ViewSoundMakers => ({
  tone: (tone) => clip(`tone ${tone}`),
  melody: (url) => clip(`melody ${url}`),
  speech: (saying) => {
    said.push(saying);
    return speaks ? clip(`say ${saying.text}`) : null;
  },
});

const speech: SpeechSettings = {
  speak: true,
  entries: [{ id: 'piper', kind: 'piper', language: null, speaks: ['de', 'en'] }],
  fallback_after_s: 3,
  output: 'auto',
  muted: [],
  short: [],
  prepare: true,
  voices: {},
};

const setup = (more: Partial<ViewSoundSetup> = {}): ViewSoundSetup => ({
  groups: false,
  on: true,
  speech,
  say: ['fastest_lap', 'race_over'],
  tones: ['fastest_lap', 'race_over'],
  ownSounds: false,
  language: 'en',
  podium: null,
  session: 'race',
  spokenName: (lane) => `Driver ${lane + 1}`,
  t,
  ...more,
});

const fastest: Announcement = { kind: 'fastest_lap', lane: 0, time_ms: 3_456 };
const made = (sound: ReturnType<typeof eventSound>) =>
  sound === null ? null : ((sound.clip as Clip & { made?: string }).made ?? 'sequence');

describe('eventSound', () => {
  it('plays nothing while the sound is off', () => {
    expect(eventSound(fastest, setup({ on: false }), makers())).toBeNull();
  });

  it('plays the tone, then speaks, tagged as spoken', () => {
    const said: Saying[] = [];
    const sound = eventSound(fastest, setup({ tones: [] }), makers(true, said));
    expect(sound?.tag).toEqual({ event: fastest, spoken: true });
    expect(made(sound)).toMatch(/^say .*Driver 1/);
    expect(said).toEqual([
      { table: speech, language: 'en', text: expect.stringContaining('3.46'), once: true },
    ]);
    const both = eventSound(fastest, setup(), makers());
    expect(made(both)).toBe('sequence');
  });

  it('only beeps where nothing is said, not tagged as spoken', () => {
    const sound = eventSound(fastest, setup({ say: [] }), makers());
    expect(made(sound)).toBe('tone fastest');
    expect(sound?.tag).toEqual({ event: fastest, spoken: false });
  });

  it('leaves out what the service mutes', () => {
    const muted = { ...speech, muted: ['fastest_lap'] };
    expect(made(eventSound(fastest, setup({ speech: muted }), makers()))).toBe('tone fastest');
  });

  it('only beeps where nobody can speak, not tagged as spoken', () => {
    const sound = eventSound(fastest, setup(), makers(false));
    expect(made(sound)).toBe('tone fastest');
    expect(sound?.tag).toEqual({ event: fastest, spoken: false });
    expect(eventSound(fastest, setup({ tones: [] }), makers(false))).toBeNull();
  });

  it('plays the winner’s melody in place of the fanfare, if the display plays own sounds', () => {
    const podium = {
      ranking: 'race',
      track_record: null,
      entries: [
        {
          position: 1,
          lane: 0,
          driver: driverRef(1, 'Anna'),
          team: null,
          melody: '/api/drivers/1/melody?v=1',
          car: null,
          laps: 10,
          time_ms: 40_000,
          best_lap_ms: 3_900,
          disqualified: false,
        },
      ],
    } as Podium;
    const over: Announcement = { kind: 'race_over', winner: 0 };
    const own = setup({ say: [], podium, ownSounds: true });
    expect(made(eventSound(over, own, makers()))).toBe('melody /api/drivers/1/melody?v=1');
    expect(made(eventSound(over, { ...own, ownSounds: false }, makers()))).toBe('tone fanfare');
  });
});

describe('heardEvents', () => {
  const pass = (lane: number): Announcement => ({ kind: 'fastest_lap', lane, time_ms: 4_000 });
  const started: Announcement = { kind: 'race_started' };
  let id = 0;
  const hear = (events: Announcement[], lanes: number[] | null = null) =>
    heardEvents(events, {
      lanes,
      atMs: 1_000,
      nextId: () => id++,
      text: (event) => event.kind,
      sound: (event) => ({ clip: clip(event.kind), tag: { event, spoken: true } }),
    });

  it('keeps the events of the lanes shown and of the race', () => {
    id = 0;
    const heard = hear([pass(0), pass(1), { kind: 'race_paused' }], [1]);
    expect(heard.anew).toBe(false);
    expect(heard.entries).toEqual([
      { id: 0, at_ms: 1_000, text: 'fastest_lap' },
      { id: 1, at_ms: 1_000, text: 'race_paused' },
    ]);
    expect(heard.clips.map((each) => each.tag?.event.kind)).toEqual(['fastest_lap', 'race_paused']);
    expect(heard.heard).toEqual([
      { event: pass(1), text: 'fastest_lap', at_ms: 1_000 },
      { event: { kind: 'race_paused' }, text: 'race_paused', at_ms: 1_000 },
    ]);
  });

  it('starts anew with a race that starts, dropping what came before it', () => {
    id = 0;
    const heard = hear([pass(0), started, pass(1)]);
    expect(heard.anew).toBe(true);
    expect(heard.entries.map((entry) => entry.text)).toEqual(['race_started', 'fastest_lap']);
    expect(heard.clips).toHaveLength(2);
    expect(heard.heard.map((each) => each.event)).toEqual([started, pass(1)]);
  });

  it('shows no entry for an event without a text, and plays nothing without a sound', () => {
    const heard = heardEvents([pass(0)], {
      lanes: null,
      atMs: 0,
      nextId: () => 0,
      text: () => null,
      sound: () => null,
    });
    expect(heard).toEqual({
      anew: false,
      entries: [],
      heard: [{ event: pass(0), text: null, at_ms: 0 }],
      clips: [],
    });
  });

  it('passes on every event of the lanes shown, with its text or none, but no other lane’s', () => {
    const heard = heardEvents([pass(0), pass(1), { kind: 'race_paused' }, pass(2)], {
      lanes: [0, 2],
      atMs: 2_500,
      nextId: () => 0,
      text: (event) => (event.kind === 'race_paused' ? 'Paused' : null),
      sound: () => null,
    });
    expect(heard.entries).toEqual([{ id: 0, at_ms: 2_500, text: 'Paused' }]);
    expect(heard.heard).toEqual([
      { event: pass(0), text: null, at_ms: 2_500 },
      { event: { kind: 'race_paused' }, text: 'Paused', at_ms: 2_500 },
      { event: pass(2), text: null, at_ms: 2_500 },
    ]);
  });
});
