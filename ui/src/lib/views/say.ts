// Which race events a display announces by voice. Each can be switched on
// or off per display; the choice is part of the view link and of presets.
// The tones, those of the start lights among them, are in `signals.ts`.

import type { Announcement, SpeechSettings } from '../protocol';
import { kindChoice } from './choice';

/** A race event that can be announced. */
export type SayKind = Announcement['kind'];

/** Every kind of race event, in the order the chooser lists them. */
export const sayKinds = [
  'all_ready',
  'to_start_positions',
  'false_start',
  'false_start_restart',
  'race_started',
  'lane_go',
  'best_start',
  'race_restarted',
  'chaos_called',
  'connection_lost',
  'start_refused',
  'race_paused',
  'race_resumed',
  'race_discarded',
  'time_up',
  'race_over',
  'heat_over',
  'heat_discarded',
  'meeting_over',
  'lap_completed',
  'personal_best',
  'fastest_lap',
  'track_record',
  'top_speed',
  'pit_stop',
  'driver_change',
  'driver_change_soon',
  'driver_change_due',
  'driver_change_rule',
  'lead_change',
  'final_lap',
  'finished',
  'knockout_warning',
  'knocked_out',
  'fuel_low',
  'fuel_empty',
  'tires_low',
  'tires_worn',
  'tires_changed',
  'rain_coming',
  'rain_ending',
  'rain_started',
  'rain_stopped',
  'penalty',
  'stop_and_go_served',
  'qualifying_run_over',
  'qualifying_group_over',
] as const satisfies readonly SayKind[];

// Fails to compile when the protocol gets a kind that is missing above.
type Missing = Exclude<SayKind, (typeof sayKinds)[number]>;
const allKindsListed: [Missing] extends [never] ? true : Missing = true;
void allKindsListed;

/** Announced unless chosen otherwise: everything but every single lap time. */
export const defaultSay: readonly SayKind[] = sayKinds.filter((kind) => kind !== 'lap_completed');

const sayChoice = kindChoice<SayKind>(sayKinds, defaultSay);

/** The known kinds among `values`, in list order, without duplicates. */
export const sayFrom = sayChoice.from;

/** The `say` parameter of a link: kinds separated by commas, empty for
 * none; `null` (not given) means the defaults. */
export const parseSay = sayChoice.parse;

/** The `say` parameter for `say`; `null` when it is the defaults. */
export const formatSay = sayChoice.format;

/** `say` with `kind` switched on or off. */
export const toggleSay = sayChoice.toggle;

/** What a display that chose `say` may announce under the service's speech
 * settings: nothing while speech is off, no muted event. `null`: not known
 * yet. */
export function spokenKinds(say: readonly SayKind[], speech: SpeechSettings | null): SayKind[] {
  if (speech === null) return [...say];
  return say.filter((kind) => speech.speak && !speech.muted.includes(kind));
}
