import { describe, expect, it } from 'vitest';
import { translate, type MessageKey, type Params } from './i18n';
import { laneSpokenLabel } from './lanes';
import type { Announcement, Lane } from './protocol';
import {
  browserClip,
  browserVoice,
  hasShortForm,
  speaker,
  speechHint,
  SpeechQueue,
  speechUrl,
  spokenText,
  spokenTime,
  type Clip,
} from './speech';
import { driverRef } from './testDrivers';

describe('spokenTime', () => {
  it('says seconds with two decimals in the language', () => {
    expect(spokenTime(4_321, 'de')).toBe('4,32');
    expect(spokenTime(4_321, 'en')).toBe('4.32');
    expect(spokenTime(64_005, 'de')).toBe('64,01');
  });
});

describe('spokenText', () => {
  const names = ['Jörg Östürk', 'Max'];
  const say = (event: Parameters<typeof spokenText>[0], language: 'de' | 'en' = 'de') =>
    spokenText(
      event,
      (lane) => names[lane],
      (key, params) => translate(language, key, params),
      language,
    );

  it('says the notices with spoken times', () => {
    expect(say({ kind: 'fastest_lap', lane: 1, time_ms: 1_705 })).toBe(
      'Schnellste Runde: Max, 1,71',
    );
    expect(say({ kind: 'lead_change', lane: 0 })).toBe('Jörg Östürk übernimmt die Führung');
    expect(say({ kind: 'race_started' })).toBe('Start!');
  });

  it('says the best start with its reaction time in seconds', () => {
    expect(say({ kind: 'best_start', lane: 1, reaction_ms: 312 })).toBe(
      'Bester Start: Max, 0,31 Sekunden',
    );
    expect(say({ kind: 'best_start', lane: 1, reaction_ms: 312 }, 'en')).toBe(
      'Best start: Max, 0.31 seconds',
    );
  });

  it('never says a last name or a year of birth, whatever the event', () => {
    const anna = driverRef(1, 'Anna Berg', { birth_year: 1987 });
    const bea = driverRef(2, 'Bea Berg', { birth_year: 2001 });
    const team = { id: 4, name: 'Racers', short_name: 'RAC', spoken_name: null, melody: null };
    const drivers = [anna, bea];
    const t = (key: MessageKey, params?: Params) => translate('en', key, params);
    const name = (lane: number) => laneSpokenLabel([{ driver: drivers[lane] } as Lane], lane, t);
    const events: Announcement[] = [
      { kind: 'lap_completed', lane: 0, lap: 2, time_ms: 4_000 },
      { kind: 'race_over', winner: 0 },
      { kind: 'meeting_over', winner: anna },
      { kind: 'penalty', lane: 0, penalty: { kind: 'disqualified' } },
      { kind: 'driver_change', lane: 0, driver: bea },
      { kind: 'driver_change_due', lane: 0, team, driver: bea },
      { kind: 'driver_change_soon', lane: 0, team, driver: bea, in_s: 60 },
      { kind: 'driver_change_rule', lane: 0, rule: 'max_stint', driver: bea },
    ];
    for (const event of events) {
      for (const short of [false, true]) {
        const text = spokenText(event, name, t, 'en', 'race', short);
        expect(text).toMatch(/Anna|Bea/);
        expect(text).not.toContain('Berg');
        expect(text).not.toMatch(/1987|2001/);
      }
    }
  });

  it('says the overall winner by spoken name, else by first name', () => {
    const winner = driverRef(3, 'Anna Berg', { spoken_name: 'Änna' });
    expect(say({ kind: 'meeting_over', winner })).toBe('Rennen beendet. Sieger: Änna');
    expect(say({ kind: 'meeting_over', winner: { ...winner, spoken_name: null } })).toBe(
      'Rennen beendet. Sieger: Anna',
    );
  });

  it('says every lap time, which the notices leave out', () => {
    expect(say({ kind: 'lap_completed', lane: 0, lap: 3, time_ms: 4_321 })).toBe(
      'Jörg Östürk, 4,32',
    );
    expect(say({ kind: 'lap_completed', lane: 1, lap: 3, time_ms: 4_321 }, 'en')).toBe('Max, 4.32');
  });
});

describe('spokenText in short form', () => {
  const names = ['Anna', 'Max'];
  const short = (
    event: Parameters<typeof spokenText>[0],
    language: 'de' | 'en' = 'de',
    session: 'race' | 'qualifying' = 'race',
  ) =>
    spokenText(
      event,
      (lane) => names[lane],
      (key, params) => translate(language, key, params),
      language,
      session,
      true,
    );

  it('says the drivers but no times, positions or numbers', () => {
    expect(short({ kind: 'fastest_lap', lane: 1, time_ms: 1_705 })).toBe('Max schnellste Runde');
    expect(short({ kind: 'personal_best', lane: 0, time_ms: 1_705 })).toBe(
      'Anna persönliche Bestzeit',
    );
    expect(short({ kind: 'finished', lane: 1, position: 2 })).toBe('Max im Ziel');
    expect(short({ kind: 'track_record', lane: 0, time_ms: 1_705 })).toBe(
      'Streckenrekord für Anna',
    );
    expect(short({ kind: 'heat_over', heat: 3 })).toBe('Lauf beendet');
    expect(short({ kind: 'heat_discarded', heat: 3 })).toBe('Lauf verworfen');
    expect(short({ kind: 'penalty', lane: 0, penalty: { kind: 'laps', laps: 1 } })).toBe(
      'Strafe für Anna',
    );
    expect(short({ kind: 'qualifying_run_over', lane: 1, position: 1 })).toBe(
      'Max Durchgang beendet',
    );
    expect(short({ kind: 'fastest_lap', lane: 1, time_ms: 1_705 }, 'de', 'qualifying')).toBe(
      'Max neue Bestzeit, vorläufig auf Pole',
    );
    expect(short({ kind: 'fastest_lap', lane: 1, time_ms: 1_705 }, 'en')).toBe('Max fastest lap');
  });

  it('says the rest as ever', () => {
    expect(short({ kind: 'lead_change', lane: 0 })).toBe('Anna übernimmt die Führung');
    expect(short({ kind: 'lap_completed', lane: 1, lap: 3, time_ms: 4_321 })).toBe('Max, 4,32');
  });

  it('knows which events have a short form', () => {
    expect(hasShortForm('fastest_lap')).toBe(true);
    expect(hasShortForm('lap_completed')).toBe(false);
    expect(hasShortForm('lead_change')).toBe(false);
  });
});

describe('speechUrl', () => {
  it('asks the service for the text in the language and voice', () => {
    expect(speechUrl('de', null, 'Start!')).toBe('/api/speech?lang=de&text=Start%21');
    expect(speechUrl('en', 'en_GB-alan-low', 'A & B')).toBe(
      '/api/speech?lang=en&voice=en_GB-alan-low&text=A+%26+B',
    );
    expect(speechUrl('de', null, 'Max, 4,32', true)).toBe(
      '/api/speech?lang=de&text=Max%2C+4%2C32&once=1',
    );
  });
});

/** Clips that end when the test says so. */
function fakePlayer() {
  const played: string[] = [];
  const stopped: string[] = [];
  const ends = new Map<string, () => void>();
  const load = (url: string): Clip => {
    let end = () => {};
    const done = new Promise<void>((resolve) => (end = resolve));
    return {
      play: () => {
        played.push(url);
        ends.set(url, end);
        return done;
      },
      stop: () => {
        stopped.push(url);
        end();
      },
    };
  };
  const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
  const end = async (url: string) => {
    ends.get(url)?.();
    await tick();
  };
  return { played, stopped, load, end, tick };
}

describe('SpeechQueue', () => {
  it('plays one announcement after the other', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue(player.load);
    queue.push('a');
    queue.push('b');
    await player.tick();
    expect(player.played).toEqual(['a']);
    await player.end('a');
    expect(player.played).toEqual(['a', 'b']);
    await player.end('b');
    queue.push('c');
    await player.tick();
    expect(player.played).toEqual(['a', 'b', 'c']);
  });

  it('drops the oldest waiting announcements when too many wait', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue(player.load, 2);
    for (const url of ['a', 'b', 'c', 'd']) queue.push(url);
    await player.tick();
    expect(player.stopped).toEqual(['b']);
    await player.end('a');
    await player.end('c');
    expect(player.played).toEqual(['a', 'c', 'd']);
  });

  it('queues a ready clip like a loaded one', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue(player.load);
    queue.push('a');
    queue.pushClip(player.load('tone'));
    await player.tick();
    await player.end('a');
    expect(player.played).toEqual(['a', 'tone']);
  });

  it('stops everything on clear and goes on with new announcements', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue(player.load);
    queue.push('a');
    queue.push('b');
    await player.tick();
    queue.clear();
    queue.push('start');
    await player.tick();
    await player.tick();
    expect(player.stopped).toEqual(['b', 'a']);
    expect(player.played).toEqual(['a', 'start']);
  });

  it('drops waiting clips a newer one makes needless', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue<string>(player.load, 5, (newer, older) => newer === older);
    queue.pushClip(player.load('a'), 'x');
    queue.pushClip(player.load('b'), 'x');
    queue.pushClip(player.load('c'), 'y');
    queue.pushClip(player.load('d'), 'x');
    queue.push('e');
    await player.tick();
    expect(player.stopped).toEqual(['b']);
    await player.end('a');
    await player.end('c');
    await player.end('d');
    expect(player.played).toEqual(['a', 'c', 'd', 'e']);
  });

  it('judges the clips of one batch together before any plays', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue<string>(player.load, 5, (newer, older) => newer === older);
    queue.pushAll([
      { clip: player.load('a'), tag: 'x' },
      { clip: player.load('b'), tag: 'y' },
      { clip: player.load('c'), tag: 'x' },
    ]);
    await player.tick();
    expect(player.stopped).toEqual(['a']);
    await player.end('b');
    expect(player.played).toEqual(['b', 'c']);
  });
});

describe('speaker', () => {
  it('lets the service speak in auto unless it has no voice for the language', () => {
    expect(speaker('auto', true, true)).toBe('server');
    expect(speaker('auto', null, true)).toBe('server');
    expect(speaker('auto', false, true)).toBe('browser');
    expect(speaker('auto', false, false)).toBeNull();
  });

  it('keeps to the service or the browser when chosen', () => {
    expect(speaker('server', false, true)).toBe('server');
    expect(speaker('browser', true, true)).toBe('browser');
    expect(speaker('browser', true, false)).toBeNull();
  });

  it('says nothing when off', () => {
    expect(speaker('off', true, true)).toBeNull();
  });
});

describe('browserVoice', () => {
  const voice = (lang: string, name: string, isDefault = false) =>
    ({ lang, name, default: isDefault }) as SpeechSynthesisVoice;

  it('takes the default voice of the language, else its first', () => {
    const voices = [voice('en-US', 'A', true), voice('de-DE', 'B'), voice('de-AT', 'C')];
    expect(browserVoice(voices, 'de')?.name).toBe('B');
    expect(browserVoice([...voices, voice('de-CH', 'D', true)], 'de')?.name).toBe('D');
    expect(browserVoice(voices, 'en')?.name).toBe('A');
  });

  it('finds none for a language without voices', () => {
    expect(browserVoice([voice('en-US', 'A', true)], 'de')).toBeNull();
    expect(browserVoice([voice('dexx', 'A')], 'de')).toBeNull();
  });
});

describe('browserClip', () => {
  class FakeSynth {
    spoken: SpeechSynthesisUtterance[] = [];
    cancelled = 0;
    voices: SpeechSynthesisVoice[] = [];
    speak(utterance: SpeechSynthesisUtterance) {
      this.spoken.push(utterance);
    }
    cancel() {
      this.cancelled++;
      this.spoken.at(-1)?.onend?.({} as SpeechSynthesisEvent);
    }
    getVoices() {
      return this.voices;
    }
  }

  class FakeUtterance {
    lang = '';
    voice: SpeechSynthesisVoice | null = null;
    onend: ((event: unknown) => void) | null = null;
    onerror: ((event: unknown) => void) | null = null;
    constructor(public text: string) {}
  }

  const make = (synth: FakeSynth) =>
    browserClip(
      'Start!',
      'de',
      synth as unknown as SpeechSynthesis,
      (text) => new FakeUtterance(text) as unknown as SpeechSynthesisUtterance,
    );

  it('speaks the text in the language and ends when the browser has spoken', async () => {
    const synth = new FakeSynth();
    synth.voices = [{ lang: 'de-DE', name: 'Anna', default: false } as SpeechSynthesisVoice];
    const played = make(synth).play();
    expect(synth.spoken).toHaveLength(1);
    const [utterance] = synth.spoken;
    expect(utterance.text).toBe('Start!');
    expect(utterance.lang).toBe('de');
    expect(utterance.voice?.name).toBe('Anna');
    utterance.onend?.({} as SpeechSynthesisEvent);
    await played;
  });

  it('ends when the browser fails', async () => {
    const synth = new FakeSynth();
    const played = make(synth).play();
    synth.spoken[0].onerror?.({} as SpeechSynthesisErrorEvent);
    await played;
  });

  it('stops what it speaks, and never speaks once stopped', async () => {
    const synth = new FakeSynth();
    const clip = make(synth);
    const played = clip.play();
    clip.stop();
    await played;
    expect(synth.cancelled).toBe(1);

    const stopped = make(synth);
    stopped.stop();
    await stopped.play();
    expect(synth.spoken).toHaveLength(1);
    expect(synth.cancelled).toBe(1);
  });
});

describe('speechHint', () => {
  it('says when nobody will speak or the browser speaks instead', () => {
    expect(speechHint('off', true, true)).toBe('off');
    expect(speechHint('server', false, true)).toBe('none');
    expect(speechHint('auto', false, true)).toBe('browser');
    expect(speechHint('auto', false, false)).toBe('none');
    expect(speechHint('browser', true, false)).toBe('no_browser');
  });

  it('says nothing while the service speaks or before it is known', () => {
    expect(speechHint('auto', true, true)).toBeNull();
    expect(speechHint('server', null, true)).toBeNull();
    expect(speechHint('browser', false, true)).toBeNull();
  });
});
