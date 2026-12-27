import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, type EntryRequest } from './api';
import type { SpeechEntry, SpeechSettings } from './protocol';
import { SpeechQueue, type Clip, type Played, type Sound } from './speech';
import { entriesFor, EntrySpeaker, type EntryStep, type Saying } from './speechEntries';

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const entry = (
  id: string,
  kind: SpeechEntry['kind'] = 'piper',
  language: string | null = null,
  speaks: string[] | null = kind === 'browser'
    ? null
    : language === null
      ? ['de', 'en']
      : [language],
): SpeechEntry => ({ id, kind, language, speaks });

const piper = entry('piper');
const espeak = entry('espeak', 'espeak-ng');
const browser = entry('browser', 'browser');

const table = (entries: SpeechEntry[], more: Partial<SpeechSettings> = {}): SpeechSettings => ({
  speak: true,
  entries,
  fallback_after_s: 3,
  output: 'auto',
  muted: [],
  short: [],
  prepare: true,
  voices: {},
  ...more,
});

const failed = (reason: string) => new ApiError('speech_failed', undefined, { reason });
/** What never comes. */
const never = 'never';

/** How the fake service answers an entry: after `after` ms with speech or
 * an error, or never. */
type Answer = { after?: number; error?: ApiError } | typeof never;
/** How a fake sound goes: it begins after `begins` ms and ends after `after`
 * ms, or it lasts until stopped. */
type Heard = { begins?: number; after?: number; how?: Played } | typeof never;

/** A display with a fake service and a fake browser. */
function display({ hasBrowser = true } = {}) {
  /** What it asked, played and stopped, with the ms since it began. */
  const log: string[] = [];
  const began = performance.now();
  const note = (what: string) => log.push(`${Math.round(performance.now() - began)} ${what}`);
  const answers = new Map<string, Answer>();
  const heard = new Map<string, Heard>();
  const requests: { request: EntryRequest; signal: AbortSignal }[] = [];
  let freed = 0;
  const sound = (name: string): Sound => {
    let finish = (_how: Played) => {};
    return {
      play: (onbegin) =>
        new Promise<Played>((resolve) => {
          note(`play ${name}`);
          finish = resolve;
          const go = heard.get(name.split(' ')[0]) ?? {};
          const { begins = 0, after = 0, how = 'spoken' as const } = go === never ? {} : go;
          setTimeout(() => onbegin?.(), begins);
          if (go !== never) setTimeout(() => resolve(how), after);
        }),
      stop: () => {
        freed++;
        note(`stop ${name}`);
        finish('stopped');
      },
    };
  };
  const names = new WeakMap<Blob, string>();
  const speaker = new EntrySpeaker({
    service: (request, signal) => {
      requests.push({ request, signal });
      note(`ask ${request.entry} ${request.text}${request.last ? ' last' : ''}`);
      return new Promise((resolve, reject) => {
        const answer = answers.get(request.entry) ?? {};
        if (answer === never) return;
        setTimeout(() => {
          const wav = new Blob();
          names.set(wav, `${request.entry} ${request.text}`);
          if (answer.error) reject(answer.error);
          else resolve(wav);
        }, answer.after ?? 0);
      });
    },
    sound: (wav) => sound(names.get(wav)!),
    browser: hasBrowser
      ? (text, language, startMs) => {
          note(`browser ${language} ${startMs}`);
          return sound(`browser ${text}`);
        }
      : null,
  });
  const steps: EntryStep[] = [];
  const saying = (settings: SpeechSettings, text = 'a'): Saying => ({
    table: settings,
    language: 'de',
    text,
    once: false,
  });
  const clip = (settings: SpeechSettings, text?: string) =>
    speaker.clip(saying(settings, text), (step) => steps.push(step));
  /** Says it, and what became of it until `ms` later. */
  const say = async (settings: SpeechSettings, ms = 60_000, text?: string) => {
    log.length = 0;
    steps.length = 0;
    void clip(settings, text)?.play();
    await vi.advanceTimersByTimeAsync(ms);
    return steps.map((step) => `${step.entry.id} ${step.result}`);
  };
  /** The names of what was asked and played, without times. */
  const done = () => log.map((line) => line.replace(/^\d+ /, ''));
  return { log, done, answers, heard, requests, speaker, saying, clip, say, freed: () => freed };
}

describe('entriesFor', () => {
  it('keeps the entries for the language in their order', () => {
    const de = entry('de', 'piper', 'de');
    const en = entry('en', 'piper', 'en');
    expect(entriesFor(table([en, espeak, de]), 'de')).toEqual([espeak, de]);
  });

  it('has none while speech is off', () => {
    expect(entriesFor(table([piper], { speak: false }), 'de')).toEqual([]);
  });
});

describe('EntrySpeaker', () => {
  it('lets the first entry speak and asks nobody else', async () => {
    const d = display();
    expect(await d.say(table([piper, espeak, browser]))).toEqual(['piper spoken']);
    expect(d.done()).toEqual(['ask piper a', 'play piper a']);
    expect(d.requests[0].request).toEqual({
      entry: 'piper',
      language: 'de',
      text: 'a',
      once: false,
      last: false,
    });
  });

  it('lets the browser speak where it stands in the table', async () => {
    const d = display();
    expect(await d.say(table([browser, piper]))).toEqual(['browser spoken']);
    expect(d.done()).toEqual(['browser de 3000', 'play browser a']);

    d.answers.set('piper', { error: failed('error') });
    expect(await d.say(table([piper, browser, espeak]))).toEqual(['piper error', 'browser spoken']);
    expect(d.done()).toEqual(['ask piper a', 'browser de 3000', 'play browser a']);

    d.heard.set('browser', { how: 'failed' });
    expect(await d.say(table([piper, browser, espeak]))).toEqual([
      'piper error',
      'browser error',
      'espeak spoken',
    ]);
  });

  it('gives the browser longer as the last one', async () => {
    const d = display();
    d.answers.set('piper', { error: failed('error') });
    await d.say(table([piper, browser]));
    expect(d.done()).toEqual(['ask piper a', 'browser de 15000', 'play browser a']);
  });

  it('goes past a browser that cannot speak', async () => {
    const d = display({ hasBrowser: false });
    expect(await d.say(table([browser, piper]))).toEqual(['browser no_browser', 'piper spoken']);
    expect(d.done()).toEqual(['ask piper a last', 'play piper a']);
  });

  it('is no clip where nobody can speak', () => {
    const d = display({ hasBrowser: false });
    expect(d.clip(table([]))).toBeNull();
    expect(d.clip(table([browser]))).toBeNull();
    expect(d.clip(table([entry('en', 'piper', 'en')]))).toBeNull();
    expect(d.clip(table([piper], { speak: false }))).toBeNull();
    expect(d.clip(table([entry('piper', 'piper', null, ['en'])]))).toBeNull();
  });

  it.each([
    [new ApiError('speech_unavailable'), 'unavailable'],
    [failed('timeout'), 'timeout'],
    [failed('error'), 'error'],
    [failed('paused'), 'paused'],
    [new ApiError('speech_busy'), 'busy'],
    [new ApiError('unknown_speech_entry'), 'unknown'],
    [new ApiError('internal'), 'refused'],
  ])('asks the next entry after %o', async (error, result) => {
    const d = display();
    d.answers.set('piper', { after: 50, error });
    expect(await d.say(table([piper, espeak]))).toEqual([`piper ${result}`, 'espeak spoken']);
    expect(d.log.slice(0, 2)).toEqual(['0 ask piper a', '50 ask espeak a last']);
    expect(d.done().at(-1)).toBe('play espeak a');
  });

  it('goes straight to the browser when the service does not answer', async () => {
    const d = display();
    d.answers.set('piper', { error: new ApiError('network') });
    expect(await d.say(table([piper, espeak, browser]))).toEqual([
      'piper network',
      'espeak network',
      'browser spoken',
    ]);
    expect(d.done()).toEqual(['ask piper a', 'browser de 15000', 'play browser a']);
  });

  it('goes to the next entry with a file it cannot play', async () => {
    const d = display();
    d.heard.set('piper', { how: 'failed' });
    expect(await d.say(table([piper, espeak]))).toEqual(['piper unplayable', 'espeak spoken']);
  });

  it('says how long the service took', async () => {
    const d = display();
    d.answers.set('piper', { after: 1_200 });
    const steps: EntryStep[] = [];
    void d.speaker.clip(d.saying(table([piper])), (step) => steps.push(step))?.play();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(steps).toEqual([{ entry: piper, result: 'spoken', ms: 1_200 }]);
  });

  it('says how long the browser took to begin', async () => {
    const steps: EntryStep[] = [];
    const speaker = new EntrySpeaker({
      service: () => Promise.reject(failed('error')),
      sound: () => ({ play: async () => 'spoken', stop: () => {} }),
      browser: () => ({ play: async () => 'spoken', stop: () => {}, tookMs: 300 }),
    });
    const saying = { table: table([browser]), language: 'de', text: 'a', once: false };
    await speaker.clip(saying, (step) => steps.push(step))?.play();
    expect(steps).toEqual([{ entry: browser, result: 'spoken', ms: 300 }]);
  });

  it('blames no entry when the browser allows no sound yet', async () => {
    const d = display();
    d.heard.set('piper', { how: 'blocked' });
    expect(await d.say(table([piper, espeak]))).toEqual(['piper blocked']);
    d.heard.set('browser', { how: 'blocked' });
    const settings = table([browser, espeak]);
    for (let i = 0; i < 4; i++) expect(await d.say(settings, 100)).toEqual(['browser blocked']);
    expect(d.done()).not.toContain('ask espeak a last');
  });
});

describe('the last entry that can speak', () => {
  const lasts = async (d: ReturnType<typeof display>, entries: SpeechEntry[]) => {
    await d.say(table(entries), 100);
    return d.done().filter((line) => line.startsWith('ask'));
  };

  it('is the one before a browser that cannot speak', async () => {
    expect(await lasts(display({ hasBrowser: false }), [piper, browser])).toEqual([
      'ask piper a last',
    ]);
    expect(await lasts(display(), [piper, browser])).toEqual(['ask piper a']);
  });

  it('is the one before entries for another language', async () => {
    expect(await lasts(display(), [piper, entry('en', 'espeak-ng', 'en')])).toEqual([
      'ask piper a last',
    ]);
  });

  it('is the one before an entry without a voice for the language, from the first time', async () => {
    const english = entry('espeak', 'espeak-ng', null, ['en']);
    const d = display();
    d.answers.set('piper', { error: failed('timeout') });
    expect(await lasts(d, [piper, english])).toEqual(['ask piper a last']);
    expect(await d.say(table([entry('gone', 'piper', 'de', []), piper, browser]))).toEqual([
      'gone unavailable',
      'piper timeout',
      'browser spoken',
    ]);
    expect(d.done()).not.toContain('ask gone a');
  });

  it('is the one before an entry found without a voice', async () => {
    const d = display();
    d.answers.set('piper', { error: failed('error') });
    d.answers.set('espeak', { error: new ApiError('speech_unavailable') });
    expect(await lasts(d, [piper, espeak])).toEqual(['ask piper a', 'ask espeak a last']);
    expect(await lasts(d, [piper, espeak])).toEqual(['ask piper a last']);
  });

  it('is the one before a paused browser, which is tried after it all the same', async () => {
    const d = display();
    d.answers.set('piper', { error: failed('error') });
    d.heard.set('browser', { how: 'failed' });
    for (let i = 0; i < 3; i++) expect(await lasts(d, [piper, browser])).toEqual(['ask piper a']);
    expect(await lasts(d, [piper, browser])).toEqual(['ask piper a last']);
    expect(d.done()).toContain('browser de 15000');
  });
});

describe('the time of the entries', () => {
  it('gives up a service that hangs a second after its limit', async () => {
    const d = display();
    d.answers.set('piper', never);
    expect(await d.say(table([piper, browser]))).toEqual(['piper network', 'browser spoken']);
    expect(d.log).toEqual(['0 ask piper a', '4000 browser de 15000', '4000 play browser a']);
    expect(d.requests[0].signal.aborted).toBe(true);
  });

  it('takes the limit of the settings', async () => {
    const d = display();
    d.answers.set('piper', never);
    await d.say(table([piper, browser], { fallback_after_s: 10 }));
    expect(d.log[1]).toBe('11000 browser de 15000');
    await d.say(table([browser, piper], { fallback_after_s: 10 }));
    expect(d.done()[0]).toBe('browser de 10000');
  });

  it('waits up to 15 s for the last one', async () => {
    const d = display();
    d.answers.set('piper', { after: 14_900 });
    expect(await d.say(table([piper]))).toEqual(['piper spoken']);
    d.answers.set('piper', never);
    expect(await d.say(table([piper]), 15_900)).toEqual([]);
    await vi.advanceTimersByTimeAsync(200);
    expect(d.requests[1].signal.aborted).toBe(true);
  });

  it.each([1, 3, 5, 15])('lets the third entry speak after two that took %i s', async (seconds) => {
    const d = display();
    // The answers take their way through the network too.
    const after = seconds * 1_000 + 900;
    for (const id of ['piper', 'espeak']) d.answers.set(id, { after, error: failed('timeout') });
    const settings = table([piper, espeak, browser], { fallback_after_s: seconds });
    expect(await d.say(settings)).toEqual(['piper timeout', 'espeak timeout', 'browser spoken']);
    expect(d.log).toEqual([
      '0 ask piper a',
      `${after} ask espeak a`,
      `${2 * after} browser de 15000`,
      `${2 * after} play browser a`,
    ]);
  });

  it('begins no entry later than 5 s past the time of two', async () => {
    const d = display();
    const entries = ['a', 'b', 'c', 'd'].map((id) => entry(id));
    const settings = table(entries, { fallback_after_s: 5 });
    for (const { id } of entries) d.answers.set(id, { after: 5_100, error: failed('timeout') });
    expect(await d.say(settings)).toEqual(['a timeout', 'b timeout', 'c timeout', 'd late']);
    // Entries that fail sooner leave time for more.
    d.answers.set('a', { after: 4_500, error: failed('error') });
    expect((await d.say(settings)).at(-1)).toBe('d timeout');
  });

  it('does not count the time behind other announcements', async () => {
    const d = display();
    d.answers.set('piper', { error: failed('error') });
    d.heard.set('browser', { how: 'failed' });
    const clip = d.clip(table([piper, browser, espeak]));
    void clip?.load?.();
    await vi.advanceTimersByTimeAsync(14_000);
    void clip?.play();
    await vi.advanceTimersByTimeAsync(100);
    expect(d.done()).toContain('play espeak a');
  });
});

describe('what a display remembers', () => {
  it('asks an entry without a voice again after a minute', async () => {
    const d = display();
    const settings = table([piper, espeak]);
    d.answers.set('piper', { error: new ApiError('speech_unavailable') });
    await d.say(settings, 59_000);
    expect(await d.say(settings, 500)).toEqual(['piper unavailable', 'espeak spoken']);
    expect(d.done()).not.toContain('ask piper a');
    await d.say(settings, 1_000);
    expect(d.done()).not.toContain('ask piper a');
    await d.say(settings);
    expect(d.done()).toContain('ask piper a');
  });

  it('forgets with other settings, but not with the same ones sent anew', async () => {
    const d = display();
    d.answers.set('piper', { error: new ApiError('speech_unavailable') });
    await d.say(table([piper, espeak]), 100);
    await d.say(table([piper, espeak], { muted: ['pit_stop'] }), 100);
    expect(d.done()).not.toContain('ask piper a');
    await d.say(table([piper, espeak, browser]), 100);
    expect(d.done()).toContain('ask piper a');
  });

  it('asks an entry at once that got a voice', async () => {
    const d = display();
    d.answers.set('piper', { error: new ApiError('speech_unavailable') });
    await d.say(table([piper, espeak]), 100);
    await d.say(table([entry('piper', 'piper', null, []), espeak]), 100);
    d.answers.set('piper', {});
    expect(await d.say(table([piper, espeak]), 100)).toEqual(['piper spoken']);
  });

  it('pauses the browser for a minute after three failures in a row', async () => {
    const d = display();
    const settings = table([browser, piper]);
    d.heard.set('browser', { how: 'failed' });
    for (let i = 0; i < 2; i++) await d.say(settings, 100);
    d.heard.set('browser', {});
    await d.say(settings, 100);
    d.heard.set('browser', { how: 'failed' });
    for (let i = 0; i < 3; i++) {
      expect(await d.say(settings, 100)).toEqual(['browser error', 'piper spoken']);
    }
    expect(await d.say(settings, 100)).toEqual(['browser paused', 'piper spoken']);
    // After it one failure begins the next pause.
    await vi.advanceTimersByTimeAsync(60_000);
    expect(await d.say(settings, 100)).toEqual(['browser error', 'piper spoken']);
    expect(await d.say(settings, 100)).toEqual(['browser paused', 'piper spoken']);
    await vi.advanceTimersByTimeAsync(60_000);
    d.heard.set('browser', {});
    expect(await d.say(settings, 100)).toEqual(['browser spoken']);
  });

  it('counts the failures of the browser by language', async () => {
    const d = display();
    const settings = table([browser, piper]);
    d.heard.set('browser', { how: 'failed' });
    for (let i = 0; i < 3; i++) await d.say(settings, 100);
    const steps: EntryStep[] = [];
    const saying = { ...d.saying(settings), language: 'en' };
    void d.speaker.clip(saying, (step) => steps.push(step))?.play();
    await vi.advanceTimersByTimeAsync(100);
    expect(steps[0].result).toBe('error');
  });
});

describe('stopping an announcement', () => {
  const settings = table([piper, espeak, browser]);

  it('asks nobody when stopped before it began', async () => {
    const d = display();
    const clip = d.clip(settings);
    clip?.stop();
    await clip?.play();
    expect(d.log).toEqual([]);
  });

  it('breaks off the request and asks no other entry', async () => {
    const d = display();
    d.answers.set('piper', never);
    const clip = d.clip(settings);
    const played = clip?.play();
    await vi.advanceTimersByTimeAsync(1_000);
    clip?.stop();
    await played;
    expect(d.requests[0].signal.aborted).toBe(true);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(d.done()).toEqual(['ask piper a']);
  });

  it('frees what is loaded and waits for its turn', async () => {
    const d = display();
    const clip = d.clip(settings);
    await vi.advanceTimersByTimeAsync(0);
    void clip?.load?.();
    await vi.advanceTimersByTimeAsync(10);
    clip?.stop();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(d.done()).toEqual(['ask piper a', 'stop piper a']);
    expect(d.freed()).toBe(1);
  });

  it.each([
    [table([piper, espeak]), 'stop piper a'],
    [table([browser, espeak]), 'stop browser a'],
  ])('stops what speaks and lets no other entry speak', async (settings, stop) => {
    const d = display();
    for (const id of ['piper', 'browser']) d.heard.set(id, never);
    const clip = d.clip(settings);
    const played = clip?.play();
    await vi.advanceTimersByTimeAsync(10);
    clip?.stop();
    await played;
    await vi.advanceTimersByTimeAsync(60_000);
    expect(d.done().at(-1)).toBe(stop);
    expect(d.done().some((line) => line.includes('espeak'))).toBe(false);
  });
});

describe('announcements in the queue', () => {
  const setup = () => {
    const d = display();
    d.heard.set('piper', never);
    const queue = new SpeechQueue<string>((newer, older) => newer === older);
    const push = (text: string, tag = text) =>
      queue.push(d.clip(table([piper, espeak]), text) as Clip, tag);
    return { d, queue, push };
  };

  it('load only the one playing and, once that is loaded, the next', async () => {
    const { d, push } = setup();
    d.answers.set('piper', { after: 500 });
    for (const text of ['a', 'b', 'c']) push(text);
    await vi.advanceTimersByTimeAsync(400);
    expect(d.done()).toEqual(['ask piper a']);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(d.log).toHaveLength(3);
    expect(d.log).toContain('500 play piper a');
    expect(d.log).toContain('500 ask piper b');
  });

  it('give way to a newer one while they load, not while they speak', async () => {
    const { d, push } = setup();
    d.answers.set('piper', { after: 500 });
    push('a', 'lead');
    await vi.advanceTimersByTimeAsync(400);
    push('b', 'lead');
    await vi.advanceTimersByTimeAsync(600);
    expect(d.log).toEqual(['0 ask piper a', '400 ask piper b', '900 play piper b']);
    push('c', 'lead');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(d.done()).toEqual(['ask piper a', 'ask piper b', 'play piper b', 'ask piper c']);
  });

  it('give way while the browser has not begun to speak, not after', async () => {
    const { d, queue } = setup();
    d.heard.set('browser', { begins: 2_000, after: 9_000 });
    const push = (text: string) =>
      queue.push(d.clip(table([browser]), text) as Clip, 'lap of Anna');
    push('a');
    await vi.advanceTimersByTimeAsync(1_000);
    push('b');
    await vi.advanceTimersByTimeAsync(2_500);
    push('c');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(d.log.filter((line) => !line.includes(' de '))).toEqual([
      '0 play browser a',
      '1000 stop browser a',
      '1000 play browser b',
    ]);
  });

  it('are dropped for a newer one while the entries before the browser time out', async () => {
    const { d, queue } = setup();
    const after = 5_100;
    for (const id of ['piper', 'espeak']) d.answers.set(id, { after, error: failed('timeout') });
    const settings = table([piper, espeak, browser], { fallback_after_s: 5 });
    const push = (text: string, tag: string) => queue.push(d.clip(settings, text) as Clip, tag);
    push('a', 'lap of Anna');
    push('b', 'lap of Ben');
    await vi.advanceTimersByTimeAsync(7_000);
    push('b2', 'lap of Ben');
    push('a2', 'lap of Anna');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(d.log.filter((line) => line.includes('play'))).toEqual([
      '17200 play browser b2',
      '27400 play browser a2',
    ]);
    expect(d.done()).not.toContain('ask piper b');
  });

  it('do not pile up while the entries before the browser time out', async () => {
    const { d, queue } = setup();
    const after = 5_100;
    for (const id of ['piper', 'espeak']) d.answers.set(id, { after, error: failed('timeout') });
    const settings = table([piper, espeak, browser], { fallback_after_s: 5 });
    for (let i = 0; i < 9; i++) queue.push(d.clip(settings, `${i}`) as Clip, `event ${i}`);
    await vi.advanceTimersByTimeAsync(200_000);
    // The one that was playing and the newest five.
    const spoken = d.done().filter((line) => line.startsWith('play'));
    expect(spoken).toEqual([0, 4, 5, 6, 7, 8].map((i) => `play browser ${i}`));
  });

  it('go on after the queue was cleared', async () => {
    const { d, queue, push } = setup();
    d.answers.set('piper', never);
    push('a');
    push('b');
    await vi.advanceTimersByTimeAsync(100);
    queue.clear();
    d.answers.set('piper', {});
    push('c');
    await vi.advanceTimersByTimeAsync(100);
    expect(d.done()).toEqual(['ask piper a', 'ask piper c', 'play piper c']);
  });
});
