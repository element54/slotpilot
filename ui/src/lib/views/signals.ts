// Short signal tones for race events, and the beeps of the start lights.
// Each display chooses per event whether it plays the tone, apart from
// whether it speaks the event (see `say.ts`); the choice is part of the view
// link (`tones`) and of presets. With both on, the tone plays first, then
// the speech.

import type { Announcement } from '../protocol';
import type { Clip } from '../speech';
import { kindChoice } from './choice';
import { sayKinds, type SayKind } from './say';

/** The sounds of the signal tones, made in `../tones.ts`. */
export type Tone = 'click' | 'best' | 'fastest' | 'bell' | 'finish' | 'fanfare' | 'warning';

/** The tone of each kind of race event, or `null` for none. Fails to
 * compile when the protocol gets a kind that is missing here. */
export const toneOf = {
  all_ready: 'bell',
  to_start_positions: null,
  false_start: 'warning',
  false_start_restart: 'warning',
  race_started: null,
  lane_go: null,
  best_start: null,
  race_restarted: null,
  chaos_called: 'warning',
  connection_lost: 'warning',
  start_refused: 'warning',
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
  knockout_warning: 'warning',
  knocked_out: 'bell',
  fuel_low: 'warning',
  fuel_empty: 'warning',
  tires_low: 'warning',
  tires_worn: 'warning',
  tires_changed: 'bell',
  rain_coming: 'warning',
  rain_ending: 'bell',
  rain_started: 'warning',
  rain_stopped: 'bell',
  penalty: 'warning',
  stop_and_go_served: null,
  qualifying_run_over: 'finish',
  qualifying_group_over: 'finish',
} as const satisfies Record<Announcement['kind'], Tone | null>;

/** A kind of race event that has a tone. */
type EventToneKind = {
  [K in keyof typeof toneOf]: (typeof toneOf)[K] extends null ? never : K;
}[keyof typeof toneOf];

/** A kind of race event that has a tone, or the beeps of the start lights. */
export type ToneKind = EventToneKind | 'start_lights';

/** Whether the race event `kind` has a tone. */
export const isToneKind = (kind: SayKind): kind is EventToneKind => toneOf[kind] !== null;

/** The start lights first, then the kinds with a tone in the order the
 * chooser lists the events. */
export const toneKinds: readonly ToneKind[] = ['start_lights', ...sayKinds.filter(isToneKind)];

/** Played unless chosen otherwise: every tone but the click of each lap. */
export const defaultTones: readonly ToneKind[] = toneKinds.filter(
  (kind) => kind !== 'lap_completed',
);

const toneChoice = kindChoice<ToneKind>(toneKinds, defaultTones);

/** The kinds with a tone among `values`, in list order, without duplicates. */
export const tonesFrom = toneChoice.from;

/** The `tones` parameter of a link: kinds separated by commas, empty for
 * none; `null` (not given) means the defaults. */
export const parseTones = toneChoice.parse;

/** The `tones` parameter for `tones`; `null` when it is the defaults. */
export const formatTones = toneChoice.format;

/** `tones` with `kind` switched on or off. */
export const toggleTone = toneChoice.toggle;

/** The tone a display with `tones` plays for `event`, if any. */
export function eventTone(event: Announcement, tones: readonly ToneKind[]): Tone | null {
  const tone = toneOf[event.kind];
  return tone !== null && tones.includes(event.kind as EventToneKind) ? tone : null;
}

/** How a display makes the sounds of an event: its tone (given the event,
 * so the end of a race may play the winner's melody instead of the
 * fanfare), and its speech (`null`: nothing to say). */
interface EventSounds {
  tone(tone: Tone, event: Announcement): Clip;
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
  if (tone !== null) clips.push(make.tone(tone, event));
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
    load: async () => {
      await Promise.all(clips.map((clip) => clip.load?.()));
    },
    // A tone goes on; the speech after it, not begun, does not.
    giveWay: () => {
      for (const clip of clips) clip.giveWay?.();
    },
  };
}
