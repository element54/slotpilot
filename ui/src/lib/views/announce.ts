// What a race view does with the race events that come: which of them its
// log shows, and what it plays for each (its tone or the winner's melody,
// then its speech, by the service or the browser).

import type { Language, Translate } from '../i18n';
import { winnerMelody } from '../melody';
import { saidOnce } from '../prepare';
import type { Announcement, Podium, SessionKind, SpeechSettings } from '../protocol';
import { speaker, speechUrl, spokenText, type Clip, type QueuedClip } from '../speech';
import { isForLanes, startsAnew, type LogEntry } from './events';
import { spokenKinds, type SayKind } from './say';
import { eventClip, type Tone, type ToneKind } from './signals';
import type { ViewAnnouncement } from './viewApi';

/** A queued race event; `spoken`: its clip speaks, not only beeps. Only
 * what is spoken makes waiting events needless. */
export interface QueuedEvent {
  event: Announcement;
  spoken: boolean;
}

/** What decides how a view sounds a race event. */
export interface ViewSoundSetup {
  /** Whether it plays anything: its sound switched on, and no replay shown
   * faster than the run. */
  on: boolean;
  /** The service's speech settings, which decide what is spoken at all
   * and in which voice; `null` while not known. */
  speech: SpeechSettings | null;
  /** The events the display speaks and those it plays a tone for. */
  say: readonly SayKind[];
  tones: readonly ToneKind[];
  /** Whether it plays the winner's own melody. */
  ownSounds: boolean;
  language: Language;
  /** Whether the service has a voice for the language; `null` while not
   * known. */
  serverSpeaks: boolean | null;
  podium: Podium | null | undefined;
  session: SessionKind | undefined;
  /** How announcements say a lane. */
  spokenName: (lane: number) => string;
  t: Translate;
}

/** How a view makes its sounds. */
export interface ViewSoundMakers {
  tone(tone: Tone): Clip;
  melody(url: string): Clip;
  /** The service's speech, from its address. */
  audio(url: string): Clip;
  /** The browser's own speech; `null` where it has none. */
  browser: ((text: string, language: Language) => Clip) | null;
}

/** The chosen tone of `event` (the winner's melody in place of the
 * fanfare), then its speech if chosen, to be queued; `null` for nothing. */
export function eventSound(
  event: Announcement,
  setup: ViewSoundSetup,
  make: ViewSoundMakers,
): QueuedClip<QueuedEvent> | null {
  if (!setup.on) return null;
  const speech = setup.speech;
  const say = spokenKinds(setup.say, speech);
  const voice = speech?.voices[setup.language] ?? null;
  const who = speaker(speech?.output ?? 'auto', setup.serverSpeaks, make.browser !== null);
  let spoken = false;
  const clip = eventClip(
    event,
    { say, tones: setup.tones },
    {
      tone: (tone, event) => {
        const melody = winnerMelody(event, setup.podium, setup.ownSounds);
        return melody === null ? make.tone(tone) : make.melody(melody);
      },
      speech: (event) => {
        const short = speech?.short.includes(event.kind) ?? false;
        const text = spokenText(
          event,
          setup.spokenName,
          setup.t,
          setup.language,
          setup.session,
          short,
        );
        if (text === null || who === null) return null;
        spoken = true;
        return who === 'browser' && make.browser !== null
          ? make.browser(text, setup.language)
          : make.audio(speechUrl(setup.language, voice, text, saidOnce(event, short)));
      },
    },
  );
  return clip === null ? null : { clip, tag: { event, spoken } };
}

/** What a view makes of race events that came together. */
export interface HeardEvents {
  /** A race started (again): the log and what waits to be said go first. */
  anew: boolean;
  /** The log's new entries, oldest first. */
  entries: LogEntry[];
  /** Every event of the lanes and of the race, oldest first, with its
   * text or `null`: what the view's `onAnnouncement` hands on. */
  heard: ViewAnnouncement[];
  /** What to play, in order. */
  clips: QueuedClip<QueuedEvent>[];
}

/** What a view showing `lanes` (`null`: all) makes of `events`: each
 * event of its lanes or of the race as heard, stamped with the race clock
 * `atMs`, an entry for each that has a text, and its sound. A race that
 * starts begins anew: what came before it in `events` goes. */
export function heardEvents(
  events: readonly Announcement[],
  how: {
    lanes: number[] | null;
    atMs: number;
    nextId: () => number;
    text: (event: Announcement) => string | null;
    sound: (event: Announcement) => QueuedClip<QueuedEvent> | null;
  },
): HeardEvents {
  let anew = false;
  let entries: LogEntry[] = [];
  let heard: ViewAnnouncement[] = [];
  let clips: QueuedClip<QueuedEvent>[] = [];
  for (const event of events) {
    if (!isForLanes(event, how.lanes)) continue;
    if (startsAnew(event)) {
      anew = true;
      entries = [];
      heard = [];
      clips = [];
    }
    const clip = how.sound(event);
    if (clip !== null) clips.push(clip);
    const text = how.text(event);
    heard.push({ event, text, at_ms: how.atMs });
    if (text !== null) entries.push({ id: how.nextId(), at_ms: how.atMs, text });
  }
  return { anew, entries, heard, clips };
}
