// Speech output of a race view: the service speaks a text into a WAV file
// (offline, Piper or eSpeak NG) that the browser of the display plays, or
// the browser speaks it itself (Web Speech API, its own voices, which may
// be online ones), as administrators chose. Announcements play one after
// the other, never on top of each other.

import { limits } from './limits';
import { formatNumber } from './format';
import { changeIn } from './teams';
import { announcementText } from './announcements';
import type { Language, MessageKey, Params } from './i18n';
import { spokenDriver } from './lanes';
import type { Announcement, SessionKind, SpeechOutput } from './protocol';
import { speedOf } from './timing';

/** Who speaks on a display under the service's `output`: `serverSpeaks`
 * whether the service has a voice for the display's language (`null`: not
 * known yet), `browserSpeaks` whether the browser can speak at all. `null`:
 * nobody. In `auto` the service speaks unless it has no voice. */
export function speaker(
  output: SpeechOutput,
  serverSpeaks: boolean | null,
  browserSpeaks: boolean,
): 'server' | 'browser' | null {
  const browser = browserSpeaks ? 'browser' : null;
  switch (output) {
    case 'auto':
      return serverSpeaks === false ? browser : 'server';
    case 'server':
      return 'server';
    case 'browser':
      return browser;
    case 'off':
      return null;
  }
}

/** The longest text the service speaks, as `MAX_TEXT_CHARS` in the
 * service's `speech.rs`. */
export const MAX_TEXT_CHARS = limits.spoken_text_chars;

/** A lap time as spoken: seconds with two decimals in the language's
 * notation, e.g. `4,32` in German. */
export function spokenTime(ms: number, language: Language): string {
  return formatNumber(ms / 1_000, language, 2, { grouping: false });
}

/** The race events that have a short form: one with the drivers' names but
 * no times, positions or numbers. */
export const shortKinds = [
  'personal_best',
  'fastest_lap',
  'track_record',
  'top_speed',
  'pit_stop',
  'fuel_low',
  'tires_low',
  'finished',
  'heat_over',
  'heat_discarded',
  'penalty',
  'qualifying_run_over',
] as const satisfies readonly Announcement['kind'][];

/** Whether race event `kind` has a short form. */
export function hasShortForm(kind: string): boolean {
  return (shortKinds as readonly string[]).includes(kind);
}

/** The short form of `event`, or `null` if it has none. */
function shortText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  session: SessionKind,
): string | null {
  switch (event.kind) {
    case 'fastest_lap':
      return session === 'qualifying'
        ? t('announce_short.qualifying_best', { name: name(event.lane) })
        : t('announce_short.fastest_lap', { name: name(event.lane) });
    case 'personal_best':
    case 'track_record':
    case 'top_speed':
    case 'pit_stop':
    case 'fuel_low':
    case 'tires_low':
    case 'finished':
    case 'penalty':
    case 'qualifying_run_over':
      return t(`announce_short.${event.kind}`, { name: name(event.lane) });
    case 'heat_over':
    case 'heat_discarded':
      return t(`announce_short.${event.kind}`);
    default:
      return null;
  }
}

/** What a display says for a race event; the same texts as the notices,
 * plus every lap time. `name(lane)` is how to say a lane's driver. `short`:
 * in the short form, if the event has one. */
export function spokenText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  language: Language,
  session: SessionKind = 'race',
  short = false,
): string | null {
  if (short) {
    const text = shortText(event, name, t, session);
    if (text !== null) return text;
  }
  const time = (ms: number) => spokenTime(ms, language);
  if (event.kind === 'lap_completed') {
    return t('speech.lap_time', { name: name(event.lane), time: time(event.time_ms) });
  }
  if (event.kind === 'driver_change_due') {
    return t('announce.driver_change_due', {
      team: event.team.spoken_name ?? event.team.name,
      name: spokenDriver(event.driver),
    });
  }
  if (event.kind === 'driver_change_rule') {
    return t(`announce.change_rule.${event.rule}`, {
      name: name(event.lane),
      driver: event.driver ? spokenDriver(event.driver) : '',
    });
  }
  if (event.kind === 'driver_change_soon') {
    return t('announce.driver_change_soon', {
      team: event.team.spoken_name ?? event.team.name,
      time: changeIn(event.in_s, t),
      name: spokenDriver(event.driver),
    });
  }
  if (event.kind === 'driver_change') {
    return t('announce.driver_change', {
      name: spokenDriver(event.driver),
    });
  }
  if (event.kind === 'pit_stop') {
    const seconds = formatNumber(Math.round(event.stood_ms / 100) / 10, language, 1);
    return t('speech.pit_stop', { name: name(event.lane), duration: seconds });
  }
  if (event.kind === 'best_start') {
    return t('speech.best_start', { name: name(event.lane), time: time(event.reaction_ms) });
  }
  if (event.kind === 'top_speed') {
    const speed = speedOf(event.speed_mm_s / 1_000, event.scale);
    const number = formatNumber(speed.kmh, language, speed.scaled ? 0 : 1, {
      upTo: true,
      grouping: false,
    });
    return t('speech.top_speed', { name: name(event.lane), speed: number });
  }
  if (event.kind === 'meeting_over' && event.winner !== null) {
    const winner = spokenDriver(event.winner);
    return t('announce.race_over_winner', { name: winner });
  }
  return announcementText(event, name, t, time, session);
}

/** Where the service speaks `text`; `voice` `null`: the language's default.
 * `once`: said only once (it holds a lap time), not worth caching. */
export function speechUrl(
  language: Language,
  voice: string | null,
  text: string,
  once = false,
): string {
  const params = new URLSearchParams({ lang: language });
  if (voice !== null) params.set('voice', voice);
  params.set('text', text);
  if (once) params.set('once', '1');
  return `/api/speech?${params}`;
}

/** A sound that is loading or loaded. `play` resolves once it has ended or
 * failed. */
export interface Clip {
  play(): Promise<void>;
  /** Stops it and frees it; it will not play. */
  stop(): void;
}

/** The most announcements that wait; older ones are dropped, since a late
 * announcement is worse than none. */
const MAX_WAITING = 5;

/** A clip waiting in a `SpeechQueue`, with what it says (`tag`). */
export interface QueuedClip<T> {
  clip: Clip;
  tag?: T;
}

/** Plays clips one after the other. Each starts loading when it is queued,
 * so the next one is ready when the one before ends. A tagged clip drops
 * the waiting ones whose tag `supersedes` says it makes needless; the one
 * playing always ends. */
export class SpeechQueue<T = never> {
  #load: (url: string) => Clip;
  #waiting: QueuedClip<T>[] = [];
  #playing: Clip | null = null;
  #max: number;
  #supersedes: (newer: T, older: T) => boolean;

  constructor(
    load: (url: string) => Clip,
    max = MAX_WAITING,
    supersedes: (newer: T, older: T) => boolean = () => false,
  ) {
    this.#load = load;
    this.#max = max;
    this.#supersedes = supersedes;
  }

  push(url: string) {
    this.pushClip(this.#load(url));
  }

  /** Queues a clip made elsewhere, e.g. a tone followed by speech. */
  pushClip(clip: Clip, tag?: T) {
    this.pushAll([{ clip, tag }]);
  }

  /** Queues clips that came together, judged against each other before
   * any of them plays. */
  pushAll(items: readonly QueuedClip<T>[]) {
    for (const item of items) {
      const { tag } = item;
      if (tag !== undefined) {
        this.#waiting = this.#waiting.filter((older) => {
          const needless = older.tag !== undefined && this.#supersedes(tag, older.tag);
          if (needless) older.clip.stop();
          return !needless;
        });
      }
      this.#waiting.push(item);
      while (this.#waiting.length > this.#max) this.#waiting.shift()?.clip.stop();
    }
    if (this.#playing === null) void this.#next();
  }

  /** Stops what plays and drops what waits. */
  clear() {
    for (const { clip } of this.#waiting) clip.stop();
    this.#waiting = [];
    this.#playing?.stop();
  }

  async #next() {
    const clip = this.#waiting.shift()?.clip;
    if (clip === undefined) return;
    this.#playing = clip;
    try {
      await clip.play();
    } finally {
      if (this.#playing === clip) this.#playing = null;
    }
    if (this.#playing === null) await this.#next();
  }
}

/** The longest an announcement may take before the next one plays. */
const CLIP_TIMEOUT_MS = 15_000;

/** A clip played by an `<audio>` element of the browser. */
export function audioClip(url: string): Clip {
  const audio = new Audio();
  audio.preload = 'auto';
  audio.src = url;
  let finish = () => {};
  return {
    play: () =>
      new Promise<void>((resolve) => {
        const timer = setTimeout(() => finish(), CLIP_TIMEOUT_MS);
        finish = () => {
          clearTimeout(timer);
          resolve();
        };
        audio.onended = () => finish();
        audio.onerror = () => finish();
        audio.play().catch(() => finish());
      }),
    stop: () => {
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      finish();
    },
  };
}

/** A clip that plays the WAV file `blob` once. */
export function blobClip(blob: Blob): Clip {
  const url = URL.createObjectURL(blob);
  const audio = new Audio(url);
  let finish = () => {};
  return {
    play: () =>
      new Promise<void>((resolve) => {
        finish = () => {
          URL.revokeObjectURL(url);
          resolve();
        };
        audio.onended = () => finish();
        audio.onerror = () => finish();
        audio.play().catch(() => finish());
      }),
    stop: () => {
      audio.pause();
      finish();
    },
  };
}

/** The browser's voice for `language`: its default one, else the first;
 * `null` if it has none, and the browser picks by language alone. */
export function browserVoice(
  voices: readonly SpeechSynthesisVoice[],
  language: string,
): SpeechSynthesisVoice | null {
  const speaks = (voice: SpeechSynthesisVoice) => {
    const lang = voice.lang.toLowerCase().replace('_', '-');
    return lang === language || lang.startsWith(`${language}-`);
  };
  const matching = voices.filter(speaks);
  return matching.find((voice) => voice.default) ?? matching[0] ?? null;
}

/** The browser's speech synthesis, if it has one. */
export function browserSynth(): SpeechSynthesis | null {
  return typeof window !== 'undefined' && 'speechSynthesis' in window
    ? window.speechSynthesis
    : null;
}

/** Lets the browser speak later: some only speak after something was
 * spoken in answer to a click. Call it from the click that turns sound on. */
export function unlockBrowserSpeech(synth: SpeechSynthesis | null = browserSynth()) {
  if (synth === null) return;
  const utterance = new SpeechSynthesisUtterance('');
  utterance.volume = 0;
  synth.speak(utterance);
}

/** A clip the browser speaks itself, in its voice for `language`. */
export function browserClip(
  text: string,
  language: string,
  synth: SpeechSynthesis,
  utter: (text: string) => SpeechSynthesisUtterance = (text) => new SpeechSynthesisUtterance(text),
): Clip {
  let stopped = false;
  let speaking = false;
  let finish = () => {};
  return {
    play: () =>
      new Promise<void>((resolve) => {
        if (stopped) {
          resolve();
          return;
        }
        const timer = setTimeout(() => finish(), CLIP_TIMEOUT_MS);
        finish = () => {
          clearTimeout(timer);
          speaking = false;
          resolve();
        };
        const utterance = utter(text);
        utterance.lang = language;
        utterance.voice = browserVoice(synth.getVoices(), language);
        utterance.onend = () => finish();
        utterance.onerror = () => finish();
        speaking = true;
        synth.speak(utterance);
      }),
    stop: () => {
      stopped = true;
      if (speaking) synth.cancel();
      finish();
    },
  };
}

/** What a display's settings say about its speech, if anything: `off`
 * nobody speaks, `none` nobody can (`server`, or `auto` with neither),
 * `browser` the browser speaks for want of a voice in the service,
 * `no_browser` the browser should speak but cannot. Arguments as for
 * `speaker`. */
export function speechHint(
  output: SpeechOutput,
  serverSpeaks: boolean | null,
  browserSpeaks: boolean,
): 'off' | 'none' | 'browser' | 'no_browser' | null {
  if (output === 'off') return 'off';
  if (output === 'browser') return browserSpeaks ? null : 'no_browser';
  if (serverSpeaks !== false) return null;
  return output === 'auto' && browserSpeaks ? 'browser' : 'none';
}
