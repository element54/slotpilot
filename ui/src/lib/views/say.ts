// Which race events a display announces by voice, and whether it plays the
// tones of the start lights. Each can be switched on or off per display;
// the choice is part of the view link and of presets.

import type { Announcement, SpeechSettings } from '../protocol';

/** A race event, or the tones of the start lights. */
export type SayKind = Announcement['kind'] | 'start_lights';

/** Every kind of race event, in the order the chooser lists them. */
export const sayKinds = [
  'start_lights',
  'false_start',
  'race_started',
  'race_restarted',
  'chaos_called',
  'connection_lost',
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
  'fuel_low',
  'fuel_empty',
  'penalty',
  'stop_and_go_served',
  'qualifying_run_over',
] as const satisfies readonly SayKind[];

// Fails to compile when the protocol gets a kind that is missing above.
type Missing = Exclude<SayKind, (typeof sayKinds)[number]>;
const allKindsListed: [Missing] extends [never] ? true : Missing = true;
void allKindsListed;

/** Announced unless chosen otherwise: everything but every single lap time. */
export const defaultSay: readonly SayKind[] = sayKinds.filter((kind) => kind !== 'lap_completed');

/** The known kinds among `values`, in list order, without duplicates. */
export function sayFrom(values: readonly unknown[]): SayKind[] {
  return sayKinds.filter((kind) => values.includes(kind));
}

/** The `say` parameter of a link: kinds separated by commas, empty for
 * none; `null` (not given) means the defaults. */
export function parseSay(text: string | null): SayKind[] {
  if (text === null) return [...defaultSay];
  return sayFrom(text.split(',').map((part) => part.trim()));
}

/** The `say` parameter for `say`; `null` when it is the defaults. */
export function formatSay(say: readonly SayKind[]): string | null {
  const sorted = sayFrom(say);
  const isDefault =
    sorted.length === defaultSay.length &&
    sorted.every((kind, index) => kind === defaultSay[index]);
  return isDefault ? null : sorted.join(',');
}

/** `say` with `kind` switched on or off. */
export function toggleSay(say: readonly SayKind[], kind: SayKind): SayKind[] {
  return say.includes(kind) ? say.filter((k) => k !== kind) : sayFrom([...say, kind]);
}

/** The race events administrators switch on or off for every display:
 * all but the start lights, which only beep. */
export const serverKinds: readonly Announcement['kind'][] = sayKinds.filter(
  (kind): kind is Announcement['kind'] => kind !== 'start_lights',
);

/** What a display that chose `say` may announce under the service's speech
 * settings: nothing spoken while speech is off, no muted event; the tones
 * of the start lights stay as chosen. `null`: not known yet. */
export function spokenKinds(say: readonly SayKind[], speech: SpeechSettings | null): SayKind[] {
  if (speech === null) return [...say];
  return say.filter(
    (kind) => kind === 'start_lights' || (speech.output !== 'off' && !speech.muted.includes(kind)),
  );
}
