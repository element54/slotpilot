// Short signal tones for race events. Each display chooses per event
// whether it plays the tone, apart from whether it speaks the event (see
// `say.ts`); the choice is part of the view link (`tones`) and of presets.
// With both on, the tone plays first, then the speech.

import type { Announcement } from '../protocol';
import type { Clip } from '../speech';
import { sayKinds, type SayKind } from './say';

/** The sounds of the signal tones, made in `../tones.ts`. */
export type Tone = 'click' | 'best' | 'fastest' | 'bell' | 'finish' | 'fanfare' | 'warning';

/** The tone of each kind of race event, or `null` for none. Fails to
 * compile when the protocol gets a kind that is missing here. */
export const toneOf = {
  false_start: 'warning',
  race_started: null,
  race_restarted: null,
  chaos_called: 'warning',
  connection_lost: 'warning',
  race_paused: 'warning',
  race_resumed: null,
  race_discarded: null,
  time_up: 'bell',
  race_over: 'fanfare',
  heat_over: 'fanfare',
  heat_discarded: null,
  meeting_over: 'fanfare',
  lap_completed: 'click',
  personal_best: 'best',
  fastest_lap: 'fastest',
  track_record: 'fanfare',
  top_speed: 'best',
  pit_stop: null,
  driver_change: null,
  driver_change_soon: null,
  driver_change_due: null,
  driver_change_rule: null,
  lead_change: null,
  final_lap: 'bell',
  finished: 'finish',
  fuel_low: 'warning',
  fuel_empty: 'warning',
  penalty: 'warning',
  stop_and_go_served: null,
  qualifying_run_over: 'finish',
} as const satisfies Record<Announcement['kind'], Tone | null>;

/** A kind of race event that has a tone. */
export type ToneKind = {
  [K in keyof typeof toneOf]: (typeof toneOf)[K] extends null ? never : K;
}[keyof typeof toneOf];

/** Whether `kind` has a tone. */
export const isToneKind = (kind: SayKind): kind is ToneKind =>
  kind in toneOf && toneOf[kind as keyof typeof toneOf] !== null;

/** The kinds with a tone, in the order the chooser lists the events. */
export const toneKinds: readonly ToneKind[] = sayKinds.filter(isToneKind);

/** Played unless chosen otherwise: every tone but the click of each lap. */
export const defaultTones: readonly ToneKind[] = toneKinds.filter(
  (kind) => kind !== 'lap_completed',
);

/** The kinds with a tone among `values`, in list order, without duplicates. */
export function tonesFrom(values: readonly unknown[]): ToneKind[] {
  return toneKinds.filter((kind) => values.includes(kind));
}

/** The `tones` parameter of a link: kinds separated by commas, empty for
 * none; `null` (not given) means the defaults. */
export function parseTones(text: string | null): ToneKind[] {
  if (text === null) return [...defaultTones];
  return tonesFrom(text.split(',').map((part) => part.trim()));
}

/** The `tones` parameter for `tones`; `null` when it is the defaults. */
export function formatTones(tones: readonly ToneKind[]): string | null {
  const sorted = tonesFrom(tones);
  const isDefault =
    sorted.length === defaultTones.length &&
    sorted.every((kind, index) => kind === defaultTones[index]);
  return isDefault ? null : sorted.join(',');
}

/** `tones` with `kind` switched on or off. */
export function toggleTone(tones: readonly ToneKind[], kind: ToneKind): ToneKind[] {
  return tones.includes(kind) ? tones.filter((k) => k !== kind) : tonesFrom([...tones, kind]);
}

/** The tone a display with `tones` plays for `event`, if any. */
export function eventTone(event: Announcement, tones: readonly ToneKind[]): Tone | null {
  const tone = toneOf[event.kind];
  return tone !== null && tones.includes(event.kind as ToneKind) ? tone : null;
}

/** How a display makes the sounds of an event: its tone, and its speech
 * (`null`: nothing to say). */
export interface EventSounds {
  tone(tone: Tone): Clip;
  speech(event: Announcement): Clip | null;
}

/** What a display plays for `event`: the tone, if chosen, then the
 * speech, if chosen, as one clip; `null` for nothing. */
export function eventClip(
  event: Announcement,
  choice: { say: readonly SayKind[]; tones: readonly ToneKind[] },
  make: EventSounds,
): Clip | null {
  const clips: Clip[] = [];
  const tone = eventTone(event, choice.tones);
  if (tone !== null) clips.push(make.tone(tone));
  if (choice.say.includes(event.kind)) {
    const speech = make.speech(event);
    if (speech !== null) clips.push(speech);
  }
  if (clips.length === 0) return null;
  return clips.length === 1 ? clips[0] : clipSequence(clips);
}

/** `clips` played one after the other as one clip. */
function clipSequence(clips: Clip[]): Clip {
  let stopped = false;
  return {
    play: async () => {
      for (const clip of clips) {
        if (stopped) return;
        await clip.play();
      }
    },
    stop: () => {
      stopped = true;
      for (const clip of clips) clip.stop();
    },
  };
}
