// How a display speaks an announcement: it goes through the entries of the
// speech table in their order until one speaks. Only the display can do
// that, as only it knows whether its browser speaks; the service is asked
// for one entry at a time and says why one does not speak
// (docs/development/ui.md, "Speech table" and "What a display speaks").

import { ApiError, type EntryRequest } from './api';
import { limits } from './limits';
import type { SpeechEntry, SpeechSettings } from './protocol';
import type { Clip, Played, Sound } from './speech';

/** How long past its time a display waits for the service's answer. After
 * that the network hangs. */
const ANSWER_MARGIN_MS = 1_000;
/** How many entries may use up their time before another begins: the third
 * always has its turn. */
const TRIED_IN_FULL = 2;
/** How long past the time of those a display still begins another: a late
 * announcement is worse than none. */
const LATE_MS = 5_000;
/** How long an entry without a voice is not asked again. */
const UNAVAILABLE_MS = 60_000;
/** The browser's entry is paused as the service pauses its own
 * (`speech_health.rs`): after so many failures in a row, for so long. */
const PAUSE_AFTER = 3;
const PAUSE_MS = 60_000;

/** What a display needs of the speech settings to find who speaks. */
export type SpeechTable = Pick<SpeechSettings, 'speak' | 'entries' | 'fallback_after_s'>;

/** What a display is to say, by whom. */
export interface Saying {
  table: SpeechTable;
  language: string;
  text: string;
  /** Said only once (it holds a lap time), not worth caching. */
  once: boolean;
}

/** How a display makes the entries speak. */
export interface EntryMakers {
  /** The service's speech as a WAV file; rejects with an `ApiError`. */
  service(request: EntryRequest, signal: AbortSignal): Promise<Blob>;
  /** Plays a WAV file. */
  sound(wav: Blob): Sound;
  /** The browser speaks, or fails if it has not begun after `startMs`;
   * `null` where it cannot speak. */
  browser: ((text: string, language: string, startMs: number) => Sound) | null;
}

/** How it went with an entry:
 *
 * - `spoken`: it spoke;
 * - `unavailable`: no program or voice for the language, which the status
 *   says without asking (then `ms` is missing);
 * - `timeout`, `error`, `paused` (after errors), `busy`: as the service or,
 *   for the browser, the display says;
 * - `unknown`: the table has just changed;
 * - `no_browser`: this browser cannot speak;
 * - `network`: the service did not answer, so its other entries are left out;
 * - `refused`: the service gave another reason;
 * - `unplayable`: the browser cannot play what the service spoke;
 * - `blocked`: the browser lets the page make no sound before a click;
 * - `late`: it was not asked, as too much time had gone;
 * - `stopped`: the announcement was stopped. */
export type EntryResult =
  | 'spoken'
  | 'unavailable'
  | 'timeout'
  | 'error'
  | 'paused'
  | 'busy'
  | 'unknown'
  | 'no_browser'
  | 'network'
  | 'refused'
  | 'unplayable'
  | 'blocked'
  | 'late'
  | 'stopped';

/** How it went with one entry of a walk. */
export interface EntryStep {
  entry: Omit<SpeechEntry, 'speaks'>;
  result: EntryResult;
  /** How long the service took to answer, or the browser to begin or fail;
   * missing if it was not asked. */
  ms?: number;
}

/** The entries of `table` that are for `language`, in their order; none
 * while speech is off. */
export function entriesFor(table: SpeechTable, language: string): SpeechEntry[] {
  if (!table.speak) return [];
  return table.entries.filter((entry) => entry.language === null || entry.language === language);
}

/** What a display learned about the entries for one language, by their ids.
 * Other settings begin with a new one. */
class Standing {
  /** Until when an entry is not asked, as it has no voice. */
  #unavailable = new Map<string, number>();
  /** The browser's failures in a row, and until when it is paused. */
  #failed = new Map<string, { times: number; until: number }>();

  unavailable(id: string): boolean {
    return (this.#unavailable.get(id) ?? 0) > performance.now();
  }

  paused(id: string): boolean {
    return (this.#failed.get(id)?.until ?? 0) > performance.now();
  }

  foundUnavailable(id: string) {
    this.#unavailable.set(id, performance.now() + UNAVAILABLE_MS);
  }

  spoke(id: string) {
    this.#failed.delete(id);
  }

  failed(id: string) {
    const times = (this.#failed.get(id)?.times ?? 0) + 1;
    // After the pause one try decides on the next.
    const until = times >= PAUSE_AFTER ? performance.now() + PAUSE_MS : 0;
    this.#failed.set(id, { times, until });
  }
}

/** Speaks announcements by the entries of the speech table, and remembers
 * between them which cannot speak now. */
export class EntrySpeaker {
  #make: EntryMakers;
  #settings = '';
  #standings = new Map<string, Standing>();

  constructor(make: EntryMakers) {
    this.#make = make;
  }

  /** `saying` as a clip that goes through the entries until one speaks;
   * `null` if none can on this display. `onstep` hears how it went with
   * each entry, in their order, up to the one that spoke. */
  clip(saying: Saying, onstep: (step: EntryStep) => void = () => {}): Clip | null {
    const entries = entriesFor(saying.table, saying.language);
    const standing = this.#standing(saying);
    const { language } = saying;
    if (!entries.some((entry) => cannotSpeak(entry, language, this.#make, standing) === null)) {
      return null;
    }
    return new EntryWalk(entries, saying, this.#make, standing, onstep);
  }

  #standing({ table, language }: Saying): Standing {
    // The status comes anew for other reasons too.
    const settings = JSON.stringify([table.entries, table.fallback_after_s]);
    if (settings !== this.#settings) {
      this.#settings = settings;
      this.#standings.clear();
    }
    let standing = this.#standings.get(language);
    if (standing === undefined) {
      standing = new Standing();
      this.#standings.set(language, standing);
    }
    return standing;
  }
}

/** Whether the service has a voice for its entry `entry` in `language`, as
 * the status says; never for the browser's. */
export function hasVoice(entry: SpeechEntry, language: string): boolean {
  return entry.speaks?.includes(language) ?? false;
}

/** Why `entry` is not worth asking on this display; `null`: it is. */
function cannotSpeak(
  entry: SpeechEntry,
  language: string,
  make: EntryMakers,
  standing: Standing,
): 'no_browser' | 'unavailable' | null {
  if (entry.kind === 'browser') return make.browser === null ? 'no_browser' : null;
  // The answer to a request may be newer than the status.
  return !hasVoice(entry, language) || standing.unavailable(entry.id) ? 'unavailable' : null;
}

/** What a failed request says about the entry. */
function resultOf(error: unknown): EntryResult {
  if (!(error instanceof ApiError)) return 'refused';
  switch (error.code) {
    case 'network':
      return 'network';
    case 'speech_unavailable':
      return 'unavailable';
    case 'speech_busy':
      return 'busy';
    case 'unknown_speech_entry':
      return 'unknown';
    case 'speech_failed': {
      const { reason } = error.details;
      return reason === 'timeout' || reason === 'paused' ? reason : 'error';
    }
    default:
      return 'refused';
  }
}

/** A promise that is resolved from outside. */
function signal(): { promise: Promise<void>; resolve: () => void } {
  let resolve = () => {};
  const promise = new Promise<void>((done) => (resolve = done));
  return { promise, resolve };
}

/** One announcement on its way through the entries. `load` asks the
 * service's; what speaks waits for `play`. */
class EntryWalk implements Clip {
  readonly #entries: readonly SpeechEntry[];
  readonly #saying: Saying;
  readonly #make: EntryMakers;
  readonly #standing: Standing;
  readonly #onstep: (step: EntryStep) => void;
  /** Its turn to sound has come, or it was stopped. */
  readonly #turn = signal();
  /** Something is ready to sound, or nobody speaks. */
  readonly #loaded = signal();
  readonly #abort = new AbortController();
  #walk: Promise<void> | null = null;
  #sound: Sound | null = null;
  /** Something sounds. */
  #speaking = false;
  /** When it is too late to begin with another entry. */
  #late = 0;
  /** The service did not answer. */
  #offline = false;

  constructor(
    entries: readonly SpeechEntry[],
    saying: Saying,
    make: EntryMakers,
    standing: Standing,
    onstep: (step: EntryStep) => void,
  ) {
    this.#entries = entries;
    this.#saying = saying;
    this.#make = make;
    this.#standing = standing;
    this.#onstep = onstep;
  }

  load(): Promise<void> {
    this.#walk ??= this.#go().finally(() => this.#loaded.resolve());
    return this.#loaded.promise;
  }

  async play() {
    void this.load();
    this.#turn.resolve();
    await this.#walk;
  }

  stop() {
    this.#abort.abort();
    this.#sound?.stop();
    this.#turn.resolve();
  }

  giveWay() {
    if (!this.#speaking) this.stop();
  }

  get #stopped() {
    return this.#abort.signal.aborted;
  }

  /** How long an entry may take in ms; the last one that can speak has
   * longer, as nobody would speak in its place. */
  #limitMs(last: boolean): number {
    const seconds = this.#saying.table.fallback_after_s;
    return (last ? Math.max(seconds, limits.speech_last_entry_s) : seconds) * 1_000;
  }

  #why(entry: SpeechEntry) {
    if (this.#offline && entry.kind !== 'browser') return 'network';
    return cannotSpeak(entry, this.#saying.language, this.#make, this.#standing);
  }

  async #go() {
    this.#late = performance.now() + TRIED_IN_FULL * this.#limitMs(false) + LATE_MS;
    for (const [index, entry] of this.#entries.entries()) {
      if (this.#stopped) return;
      const last = !this.#entries
        .slice(index + 1)
        .some((other) => this.#why(other) === null && !this.#standing.paused(other.id));
      const step = await this.#try(entry, last);
      this.#onstep({ entry, ...step });
      if (['spoken', 'blocked', 'stopped', 'late'].includes(step.result)) return;
      if (step.result === 'unavailable' && step.ms !== undefined) {
        this.#standing.foundUnavailable(entry.id);
      }
      if (step.result === 'network') this.#offline = true;
    }
  }

  async #try(entry: SpeechEntry, last: boolean): Promise<Omit<EntryStep, 'entry'>> {
    const why = this.#why(entry);
    if (why !== null) return { result: why };
    // The service does the same with its own: the last one is asked.
    if (this.#standing.paused(entry.id) && !last) return { result: 'paused' };
    if (performance.now() > this.#late) return { result: 'late' };
    return entry.kind === 'browser' ? this.#byBrowser(entry, last) : this.#byService(entry, last);
  }

  async #byService(entry: SpeechEntry, last: boolean): Promise<Omit<EntryStep, 'entry'>> {
    const { language, text, once } = this.#saying;
    const asked = performance.now();
    const answer = await this.#ask({ entry: entry.id, language, text, once, last });
    const ms = performance.now() - asked;
    if (!(answer instanceof Blob)) return { result: answer, ms };
    const played = await this.#play(this.#make.sound(answer));
    return { result: played === 'failed' ? 'unplayable' : played, ms };
  }

  /** What the service answers. The network may hang and `stop` may come. */
  async #ask(request: EntryRequest): Promise<Blob | EntryResult> {
    const breakOff = new AbortController();
    let giveUp = (_why: EntryResult) => {};
    const givenUp = new Promise<EntryResult>((resolve) => (giveUp = resolve));
    const stop = () => giveUp('stopped');
    this.#abort.signal.addEventListener('abort', stop);
    const timer = setTimeout(
      () => giveUp('network'),
      this.#limitMs(request.last) + ANSWER_MARGIN_MS,
    );
    try {
      return await Promise.race([
        this.#make.service(request, breakOff.signal).catch(resultOf),
        givenUp,
      ]);
    } finally {
      clearTimeout(timer);
      this.#abort.signal.removeEventListener('abort', stop);
      breakOff.abort();
    }
  }

  async #byBrowser(entry: SpeechEntry, last: boolean): Promise<Omit<EntryStep, 'entry'>> {
    const { language, text } = this.#saying;
    const sound = this.#make.browser?.(text, language, this.#limitMs(last));
    if (sound === undefined) return { result: 'no_browser' };
    const played = await this.#play(sound);
    if (played === 'spoken') this.#standing.spoke(entry.id);
    if (played === 'failed') this.#standing.failed(entry.id);
    return { result: played === 'failed' ? 'error' : played, ms: sound.tookMs };
  }

  /** Plays `sound` once its turn has come. */
  async #play(sound: Sound): Promise<Played> {
    this.#sound = sound;
    this.#loaded.resolve();
    const waited = performance.now();
    await this.#turn.promise;
    // The time behind others is not that of the entries.
    this.#late += performance.now() - waited;
    if (this.#stopped) return 'stopped';
    try {
      // The browser may take seconds to begin; until then it gives way.
      const played = await sound.play(() => (this.#speaking = true));
      return this.#stopped ? 'stopped' : played;
    } catch {
      return 'failed';
    } finally {
      this.#speaking = false;
      this.#sound = null;
    }
  }
}
