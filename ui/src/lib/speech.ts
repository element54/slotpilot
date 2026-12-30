// Speech output of a race view: the service speaks a text into a WAV file
// (offline, Piper or eSpeak NG) that the browser of the display plays, or
// the browser speaks it itself (Web Speech API, its own voices, which may
// be online ones). Who speaks, the table of administrators says: see
// `speechEntries.ts`. Announcements play one after the other, never on top
// of each other.

import { limits } from './limits';
import { formatNumber } from './format';
import { changeIn } from './teams';
import { announcementText } from './announcements';
import type { Language, MessageKey, Params } from './i18n';
import { spokenDriver } from './lanes';
import type { Announcement, SessionKind, SpeechSettings } from './protocol';
import { entriesFor, hasVoice } from './speechEntries';
import { speedOf } from './timing';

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
  'qualifying_group_over',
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
  groups: boolean,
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
    case 'heat_discarded':
      if (session !== 'qualifying') return t('announce_short.heat_discarded');
      return t(`announce_short.qualifying_${groups ? 'group' : 'run'}_discarded`);
    case 'heat_over':
    case 'qualifying_group_over':
      return t(`announce_short.${event.kind}`);
    default:
      return null;
  }
}

/** What a display says for a race event; the same texts as the notices,
 * plus every lap time. `name(lane)` is how to say a lane's driver. `short`:
 * in the short form, if the event has one; `groups`: a qualifying is driven
 * in groups. */
export function spokenText(
  event: Announcement,
  name: (lane: number) => string,
  t: (key: MessageKey, params?: Params) => string,
  language: Language,
  session: SessionKind = 'race',
  short = false,
  groups = false,
): string | null {
  if (short) {
    const text = shortText(event, name, t, session, groups);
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
    if (session === 'practice') {
      return t('announce.session_over_first', { kind: t('kind.practice'), name: winner });
    }
    const over = session === 'qualifying' ? 'qualifying_over_pole' : 'race_over_winner';
    return t(`announce.${over}`, { name: winner });
  }
  if (event.kind === 'qualifying_group_over' && event.leader !== null) {
    return t('announce.qualifying_group_over_leader', {
      group: event.group,
      name: spokenDriver(event.leader),
    });
  }
  return announcementText(event, name, t, language, time, session, groups);
}

/** A sound to be played once. `play` resolves once it has ended, failed or
 * was stopped. */
export interface Clip {
  play(): Promise<void>;
  /** Stops it and frees it; it will not play. */
  stop(): void;
  /** Begins what takes time before it can play, if it has not begun yet;
   * resolves once that is done or in vain, never rejects. `play` does it
   * too. Missing: nothing takes time. */
  load?(): Promise<void>;
  /** A newer clip makes this one, which plays, needless: it leaves out what
   * it has not begun to say, while what already sounds ends. Missing: it
   * just ends. */
  giveWay?(): void;
}

/** The most announcements that wait; older ones are dropped, since a late
 * announcement is worse than none. */
const MAX_WAITING = 5;

/** A clip waiting in a `SpeechQueue`, with what it says (`tag`). */
export interface QueuedClip<T> {
  clip: Clip;
  tag?: T;
}

/** Plays clips one after the other. Only the one playing and, once that has
 * loaded, the next one load, so they do not hold each other up in the
 * service and what is dropped before its turn is never made. A tagged clip
 * drops the waiting ones whose tag `supersedes` says it makes needless; the
 * one playing gives way as far as it has not begun to speak. */
export class SpeechQueue<T = never> {
  #waiting: QueuedClip<T>[] = [];
  #playing: (QueuedClip<T> & { loaded: boolean }) | null = null;
  #max: number;
  #supersedes: (newer: T, older: T) => boolean;

  constructor(supersedes: (newer: T, older: T) => boolean = () => false, max = MAX_WAITING) {
    this.#supersedes = supersedes;
    this.#max = max;
  }

  push(clip: Clip, tag?: T) {
    this.pushAll([{ clip, tag }]);
  }

  /** Queues clips that came together, judged against each other before
   * any of them plays. */
  pushAll(items: readonly QueuedClip<T>[]) {
    for (const item of items) {
      const { tag } = item;
      if (tag !== undefined) {
        const needless = (older: QueuedClip<T>) =>
          older.tag !== undefined && this.#supersedes(tag, older.tag);
        for (const older of this.#waiting) if (needless(older)) older.clip.stop();
        this.#waiting = this.#waiting.filter((older) => !needless(older));
        if (this.#playing !== null && needless(this.#playing)) this.#playing.clip.giveWay?.();
      }
      this.#waiting.push(item);
      while (this.#waiting.length > this.#max) this.#waiting.shift()?.clip.stop();
    }
    if (this.#playing === null) void this.#next();
    else this.#loadNext();
  }

  /** Stops what plays and drops what waits. */
  clear() {
    for (const { clip } of this.#waiting) clip.stop();
    this.#waiting = [];
    this.#playing?.clip.stop();
  }

  #loadNext() {
    if (this.#playing?.loaded) void this.#waiting[0]?.clip.load?.();
  }

  async #next() {
    const item = this.#waiting.shift();
    if (item === undefined) return;
    const { clip } = item;
    const playing = { ...item, loaded: false };
    this.#playing = playing;
    void Promise.resolve(clip.load?.()).then(() => {
      playing.loaded = true;
      if (this.#playing === playing) this.#loadNext();
    });
    try {
      await clip.play();
    } finally {
      if (this.#playing === playing) this.#playing = null;
    }
    if (this.#playing === null) await this.#next();
  }
}

/** The longest an announcement may take before the next one plays. */
const CLIP_TIMEOUT_MS = 15_000;

/** How a sound went: it was heard, could not be played, the browser does
 * not let the page sound before a click, or it was stopped. */
export type Played = 'spoken' | 'failed' | 'blocked' | 'stopped';

/** What says one announcement, and tells how that went. */
export interface Sound {
  /** `onbegin` hears when it begins to sound, which may be long after. */
  play(onbegin?: () => void): Promise<Played>;
  /** Stops it and frees it; it will not play. */
  stop(): void;
  /** How long the browser took to begin speaking, or to fail; missing
   * before that, and for a file. */
  readonly tookMs?: number;
}

/** `sound` as a clip, for whom it does not matter how it went. */
function clipOf(sound: Sound): Clip {
  return {
    play: async () => {
      await sound.play();
    },
    stop: () => sound.stop(),
  };
}

/** Plays the WAV file `blob` once, for at most 15 s. */
export function blobSound(blob: Blob): Sound {
  const url = URL.createObjectURL(blob);
  const audio = new Audio(url);
  let finish = (_how: Played) => {};
  /** How it ended; `null`: not yet. */
  let ended: Played | null = null;
  const end = (how: Played) => {
    if (ended !== null) return;
    ended = how;
    URL.revokeObjectURL(url);
    finish(how);
  };
  return {
    play: (onbegin) =>
      new Promise<Played>((resolve) => {
        if (ended !== null) {
          resolve(ended);
          return;
        }
        const timer = setTimeout(() => {
          audio.pause();
          end('spoken');
        }, CLIP_TIMEOUT_MS);
        finish = (how) => {
          clearTimeout(timer);
          resolve(how);
        };
        audio.onended = () => end('spoken');
        audio.onerror = () => end('failed');
        audio.play().then(
          () => onbegin?.(),
          (error: unknown) => {
            end((error as Error | null)?.name === 'NotAllowedError' ? 'blocked' : 'failed');
          },
        );
      }),
    stop: () => {
      audio.pause();
      end('stopped');
    },
  };
}

/** A clip that plays the WAV file `blob` once. */
export function blobClip(blob: Blob): Clip {
  return clipOf(blobSound(blob));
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

const newUtterance = (text: string) => new SpeechSynthesisUtterance(text);

/** The browser speaks `text` itself, in its voice for `language`. It fails
 * if it has not begun after `startMs`. */
export function browserSound(
  text: string,
  language: string,
  synth: SpeechSynthesis,
  startMs = CLIP_TIMEOUT_MS,
  utter: (text: string) => SpeechSynthesisUtterance = newUtterance,
): Sound {
  let stopped = false;
  let finish: ((how: Played, cancel?: boolean) => void) | null = null;
  let tookMs: number | undefined;
  return {
    get tookMs() {
      return tookMs;
    },
    play: (onbegin) =>
      new Promise<Played>((resolve) => {
        if (stopped) {
          resolve('stopped');
          return;
        }
        const utterance = utter(text);
        const asked = performance.now();
        const took = () => (tookMs ??= performance.now() - asked);
        let timer = setTimeout(() => finish?.('failed', true), startMs);
        finish = (how, cancel = false) => {
          finish = null;
          if (how === 'failed') took();
          clearTimeout(timer);
          utterance.onstart = utterance.onend = utterance.onerror = null;
          if (cancel) synth.cancel();
          resolve(how);
        };
        utterance.lang = language;
        utterance.voice = browserVoice(synth.getVoices(), language);
        utterance.onstart = () => {
          took();
          clearTimeout(timer);
          timer = setTimeout(() => finish?.('spoken', true), CLIP_TIMEOUT_MS);
          onbegin?.();
        };
        utterance.onend = () => finish?.('spoken');
        utterance.onerror = (event) =>
          finish?.(event.error === 'not-allowed' ? 'blocked' : 'failed');
        synth.speak(utterance);
      }),
    stop: () => {
      stopped = true;
      finish?.('stopped', true);
    },
  };
}

/** A clip the browser speaks itself, in its voice for `language`. */
export function browserClip(
  text: string,
  language: string,
  synth: SpeechSynthesis,
  utter: (text: string) => SpeechSynthesisUtterance = newUtterance,
): Clip {
  return clipOf(browserSound(text, language, synth, CLIP_TIMEOUT_MS, utter));
}

/** What to say about the speech of a display for `language`, by the speech
 * settings (`null`: not known yet):
 *
 * - `off`: announcements are not spoken at all;
 * - `browser`: the browser speaks, but only because no entry before it has
 *   a voice;
 * - `no_browser`: only the browser is to speak, and it cannot;
 * - `none`: nobody can speak;
 * - `null`: nothing, the first who can speak is meant to.
 *
 * `browserSpeaks` is whether the browser can speak at all. */
export function speechHint(
  table: SpeechSettings | null,
  language: string,
  browserSpeaks: boolean,
): 'off' | 'none' | 'browser' | 'no_browser' | null {
  if (table === null) return null;
  if (!table.speak) return 'off';
  const entries = entriesFor(table, language);
  let voiceMissing = false;
  for (const entry of entries) {
    if (entry.kind === 'browser') {
      if (browserSpeaks) return voiceMissing ? 'browser' : null;
      continue;
    }
    if (hasVoice(entry, language)) return null;
    voiceMissing = true;
  }
  return entries.length > 0 && !voiceMissing ? 'no_browser' : 'none';
}
