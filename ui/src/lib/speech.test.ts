import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Voice } from './api';
import { translate, type MessageKey, type Params } from './i18n';
import { laneSpokenLabel } from './lanes';
import type { Announcement, Lane, SpeechEntry } from './protocol';
import {
  blobSound,
  browserClip,
  browserSound,
  browserVoice,
  hasShortForm,
  speechHint,
  SpeechQueue,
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

  it('names who was best in a practice though they have no lane any more', () => {
    const winner = driverRef(3, 'Anna Berg', { spoken_name: 'Änna' });
    const t = (key: MessageKey, params?: Params) => translate('de', key, params);
    expect(spokenText({ kind: 'meeting_over', winner }, String, t, 'de', 'practice', false)).toBe(
      'Training beendet. Platz 1: Änna',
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
    expect(short({ kind: 'qualifying_group_over', group: 2, leader: null })).toBe('Gruppe beendet');
    expect(short({ kind: 'heat_discarded', heat: 3 }, 'de', 'qualifying')).toBe(
      'Durchgang verworfen',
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
    const queue = new SpeechQueue();
    queue.push(player.load('a'));
    queue.push(player.load('b'));
    await player.tick();
    expect(player.played).toEqual(['a']);
    await player.end('a');
    expect(player.played).toEqual(['a', 'b']);
    await player.end('b');
    queue.push(player.load('c'));
    await player.tick();
    expect(player.played).toEqual(['a', 'b', 'c']);
  });

  it('drops the oldest waiting announcements when too many wait', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue(undefined, 2);
    for (const url of ['a', 'b', 'c', 'd']) queue.push(player.load(url));
    await player.tick();
    expect(player.stopped).toEqual(['b']);
    await player.end('a');
    await player.end('c');
    expect(player.played).toEqual(['a', 'c', 'd']);
  });

  it('stops everything on clear and goes on with new announcements', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue();
    queue.push(player.load('a'));
    queue.push(player.load('b'));
    await player.tick();
    queue.clear();
    queue.push(player.load('start'));
    await player.tick();
    await player.tick();
    expect(player.stopped).toEqual(['b', 'a']);
    expect(player.played).toEqual(['a', 'start']);
  });

  it('drops waiting clips a newer one makes needless', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue<string>((newer, older) => newer === older);
    queue.push(player.load('a'), 'x');
    queue.push(player.load('b'), 'x');
    queue.push(player.load('c'), 'y');
    queue.push(player.load('d'), 'x');
    queue.push(player.load('e'));
    await player.tick();
    expect(player.stopped).toEqual(['b']);
    await player.end('a');
    await player.end('c');
    await player.end('d');
    expect(player.played).toEqual(['a', 'c', 'd', 'e']);
  });

  it('judges the clips of one batch together before any plays', async () => {
    const player = fakePlayer();
    const queue = new SpeechQueue<string>((newer, older) => newer === older);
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

  /** A clip that takes until `loaded` before it can play. */
  const loading = (player: ReturnType<typeof fakePlayer>, name: string, log: string[]) => {
    let loaded = () => {};
    const done = new Promise<void>((resolve) => (loaded = resolve));
    const clip: Clip = {
      ...player.load(name),
      load: () => {
        log.push(`load ${name}`);
        return done;
      },
      giveWay: () => log.push(`give way ${name}`),
    };
    return { clip, loaded: () => loaded() };
  };

  it('loads the next clip once the one playing has loaded, and no other', async () => {
    const player = fakePlayer();
    const log: string[] = [];
    const queue = new SpeechQueue();
    const [a, b, c] = ['a', 'b', 'c'].map((name) => loading(player, name, log));
    for (const { clip } of [a, b, c]) queue.push(clip);
    await player.tick();
    expect(log).toEqual(['load a']);
    a.loaded();
    await player.tick();
    expect(log).toEqual(['load a', 'load b']);
    b.loaded();
    await player.tick();
    expect(log).not.toContain('load c');
  });

  it('asks the clip playing to give way to one that makes it needless', async () => {
    const player = fakePlayer();
    const log: string[] = [];
    const queue = new SpeechQueue<string>((newer, older) => newer === older);
    queue.push(loading(player, 'a', log).clip, 'x');
    queue.push(player.load('b'), 'y');
    expect(log).not.toContain('give way a');
    queue.push(player.load('c'), 'x');
    expect(log).toContain('give way a');
    expect(player.stopped).toEqual([]);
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

describe('browserSound', () => {
  afterEach(() => void vi.useRealTimers());

  const speak = (startMs?: number) => {
    vi.useFakeTimers();
    const spoken: SpeechSynthesisUtterance[] = [];
    const synth = {
      speak: (utterance: SpeechSynthesisUtterance) => spoken.push(utterance),
      cancel: vi.fn(),
      getVoices: () => [],
    };
    const sound = browserSound(
      'Start!',
      'de',
      synth as unknown as SpeechSynthesis,
      startMs,
      (text) => ({ text }) as SpeechSynthesisUtterance,
    );
    const how = vi.fn();
    const begun = vi.fn();
    void sound.play(begun).then(how);
    return { utterance: spoken[0], synth, how, begun, sound };
  };

  it('fails, and is cancelled, if it does not begin in time', async () => {
    const { synth, how, sound } = speak(3_000);
    await vi.advanceTimersByTimeAsync(2_999);
    expect(how).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(how).toHaveBeenCalledWith('failed');
    expect(sound.tookMs).toBe(3_000);
    expect(synth.cancel).toHaveBeenCalledOnce();
  });

  it('may speak longer than it had to begin', async () => {
    const { utterance, synth, how, begun, sound } = speak(3_000);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(begun).not.toHaveBeenCalled();
    utterance.onstart?.({} as SpeechSynthesisEvent);
    expect(begun).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(how).not.toHaveBeenCalled();
    utterance.onend?.({} as SpeechSynthesisEvent);
    await vi.advanceTimersByTimeAsync(0);
    expect(how).toHaveBeenCalledWith('spoken');
    expect(sound.tookMs).toBe(2_000);
    expect(synth.cancel).not.toHaveBeenCalled();
  });

  it('tells a failure from a page that may not sound yet', async () => {
    for (const [error, result] of [
      ['not-allowed', 'blocked'],
      ['synthesis-failed', 'failed'],
    ]) {
      const { utterance, how } = speak();
      utterance.onerror?.({ error } as SpeechSynthesisErrorEvent);
      await vi.advanceTimersByTimeAsync(0);
      expect(how).toHaveBeenCalledWith(result);
    }
  });
});

describe('blobSound', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  /** A sound of an `<audio>` element whose `play` does as told. */
  const make = (play: () => Promise<void> = async () => {}) => {
    const audio = {
      play,
      pause: vi.fn(),
      onended: null as (() => void) | null,
      onerror: null as (() => void) | null,
    };
    vi.stubGlobal(
      'Audio',
      vi.fn(function () {
        return audio;
      }),
    );
    vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:a');
    const revoke = vi.spyOn(URL, 'revokeObjectURL').mockReturnValue();
    return { audio, revoke, sound: blobSound(new Blob()) };
  };

  it('frees its file once it has ended', async () => {
    const { audio, revoke, sound } = make();
    const played = sound.play();
    expect(revoke).not.toHaveBeenCalled();
    audio.onended?.();
    expect(await played).toBe('spoken');
    expect(revoke).toHaveBeenCalledExactlyOnceWith('blob:a');
  });

  it('says when it begins, which it does not while the page may not sound', async () => {
    const begun = vi.fn();
    const { audio, sound } = make();
    const played = sound.play(begun);
    expect(begun).not.toHaveBeenCalled();
    await Promise.resolve();
    expect(begun).toHaveBeenCalledOnce();
    audio.onended?.();
    await played;

    begun.mockClear();
    const refuse = () => Promise.reject(new DOMException('no', 'NotAllowedError'));
    await make(refuse).sound.play(begun);
    expect(begun).not.toHaveBeenCalled();
  });

  it('frees its file when stopped, played or not', async () => {
    const { audio, revoke, sound } = make();
    const played = sound.play();
    sound.stop();
    expect(await played).toBe('stopped');
    expect(audio.pause).toHaveBeenCalled();
    expect(revoke).toHaveBeenCalledOnce();

    const waiting = make();
    waiting.revoke.mockClear();
    waiting.sound.stop();
    expect(waiting.revoke).toHaveBeenCalledOnce();
    expect(await waiting.sound.play()).toBe('stopped');
  });

  it('tells a file it cannot play from a page that may not sound yet', async () => {
    const refuse = (name: string) => () => Promise.reject(new DOMException('no', name));
    expect(await make(refuse('NotAllowedError')).sound.play()).toBe('blocked');
    expect(await make(refuse('NotSupportedError')).sound.play()).toBe('failed');
  });
});

describe('speechHint', () => {
  const entry = (
    kind: SpeechEntry['kind'],
    speaks: string[] | null,
    language: string | null = null,
  ): SpeechEntry => ({ id: kind, kind, language, speaks });
  const browser = entry('browser', null);
  /** Piper and eSpeak NG with a voice for German, and without. */
  const piper = entry('piper', ['de']);
  const espeak = entry('espeak-ng', ['de', 'en']);
  const noPiper = entry('piper', ['en']);
  const noEspeak = entry('espeak-ng', []);

  /** The hint of a display that speaks German. */
  const hint = (entries: SpeechEntry[], { browserSpeaks = true, speak = true } = {}) =>
    speechHint(
      {
        speak,
        entries,
        fallback_after_s: 3,
        output: 'auto',
        muted: [],
        short: [],
        prepare: true,
        voices: {},
      },
      'de',
      browserSpeaks,
    );

  it('says nothing while the first who can speak is meant to', () => {
    expect(hint([piper, espeak, browser])).toBeNull();
    // Another entry of the service speaks for the first.
    expect(hint([noPiper, espeak, browser])).toBeNull();
    expect(hint([browser, noPiper])).toBeNull();
    expect(hint([browser, piper], { browserSpeaks: false })).toBeNull();
  });

  it('says nothing where only the browser is set up and speaks', () => {
    expect(hint([browser])).toBeNull();
  });

  it('says that speech is off', () => {
    expect(hint([piper, browser], { speak: false })).toBe('off');
    expect(hint([], { speak: false })).toBe('off');
  });

  it('says that the browser speaks for want of a voice before it', () => {
    expect(hint([noPiper, noEspeak, browser])).toBe('browser');
    expect(hint([noPiper, browser, espeak])).toBe('browser');
    // The voice chosen is gone, though Piper may have another one.
    expect(hint([entry('piper', [], 'de'), browser])).toBe('browser');
  });

  it('says that nobody can speak', () => {
    expect(hint([noPiper, noEspeak])).toBe('none');
    expect(hint([noPiper, browser], { browserSpeaks: false })).toBe('none');
    expect(hint([])).toBe('none');
  });

  it('says that only the browser is set up and cannot speak', () => {
    expect(hint([browser], { browserSpeaks: false })).toBe('no_browser');
  });

  it('goes by the entries for the language', () => {
    expect(hint([entry('espeak-ng', ['en'], 'en'), browser])).toBeNull();
    expect(hint([entry('browser', null, 'en')])).toBe('none');
  });

  it('waits for the settings', () => {
    expect(speechHint(null, 'de', false)).toBeNull();
  });
});
