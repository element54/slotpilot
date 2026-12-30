// The race events a display may announce (`say.ts`) or play a tone for
// (`signals.ts`), in the groups the view chooser shows them in: each event
// in exactly one group, with counts of what is on and switches for a group
// or for all events at once.

import { defaultSay, sayFrom, sayKinds, type SayKind } from './say';
import { defaultTones, isToneKind, toneKinds, tonesFrom, type ToneKind } from './signals';

/** A row of the chooser: a race event, or the beeps of the start lights,
 * which have a tone but no announcement. */
export type SoundEvent = SayKind | 'start_lights';

/** The groups of race events, in the order the chooser shows them, each
 * with its events in the order of its rows. */
export const soundGroups = [
  {
    id: 'start',
    events: [
      'start_lights',
      'all_ready',
      'to_start_positions',
      'false_start',
      'false_start_restart',
      'race_started',
      'lane_go',
      'best_start',
      'race_restarted',
      'race_paused',
      'race_resumed',
      'chaos_called',
      'race_discarded',
      'time_up',
      'final_lap',
      'finished',
      'race_over',
      'qualifying_run_over',
      'qualifying_group_over',
    ],
  },
  {
    id: 'heats',
    events: ['heat_over', 'heat_discarded', 'meeting_over', 'knockout_warning', 'knocked_out'],
  },
  {
    id: 'laps',
    events: [
      'lap_completed',
      'personal_best',
      'fastest_lap',
      'track_record',
      'top_speed',
      'lead_change',
    ],
  },
  {
    id: 'pits',
    events: ['pit_stop', 'fuel_low', 'fuel_empty', 'tires_low', 'tires_worn', 'tires_changed'],
  },
  { id: 'weather', events: ['rain_coming', 'rain_started', 'rain_ending', 'rain_stopped'] },
  {
    id: 'driver_change',
    events: ['driver_change', 'driver_change_soon', 'driver_change_due', 'driver_change_rule'],
  },
  { id: 'penalties', events: ['penalty', 'stop_and_go_served'] },
  { id: 'technical', events: ['connection_lost', 'start_refused'] },
] as const satisfies readonly { id: string; events: readonly SoundEvent[] }[];

export type SoundGroup = (typeof soundGroups)[number];
export type SoundGroupId = SoundGroup['id'];

// Fails to compile when an event is in no group; the tests check that none
// is in two.
type Ungrouped = Exclude<SoundEvent, SoundGroup['events'][number]>;
const allGrouped: [Ungrouped] extends [never] ? true : Ungrouped = true;
void allGrouped;

/** The announcement of `event`; `null` for the start lights, which only
 * beep. */
export const sayKindOf = (event: SoundEvent): SayKind | null =>
  event === 'start_lights' ? null : event;

/** The tone of `event`; `null` for an event without one. */
export const toneKindOf = (event: SoundEvent): ToneKind | null =>
  event === 'start_lights' || isToneKind(event) ? event : null;

/** What a display plays: the events it announces and those with a tone. */
export interface SoundChoice {
  say: SayKind[];
  tones: ToneKind[];
}

/** How many of some announcements or tones are on, of how many. */
export interface Count {
  on: number;
  of: number;
}

const countOf = <K>(kinds: readonly K[], chosen: readonly K[]): Count => ({
  on: kinds.filter((kind) => chosen.includes(kind)).length,
  of: kinds.length,
});

const saysOf = (events: readonly SoundEvent[]) =>
  events.map(sayKindOf).filter((kind) => kind !== null);
const tonesOf = (events: readonly SoundEvent[]) =>
  events.map(toneKindOf).filter((kind) => kind !== null);

/** How many of the announcements and of the tones of `events` are on. */
export function soundCounts(
  events: readonly SoundEvent[],
  choice: SoundChoice,
): { say: Count; tones: Count } {
  return {
    say: countOf(saysOf(events), choice.say),
    tones: countOf(tonesOf(events), choice.tones),
  };
}

/** How many of all announcements and of all tones are on. */
export function totalCounts(choice: SoundChoice): { say: Count; tones: Count } {
  return {
    say: countOf(sayKinds, choice.say),
    tones: countOf(toneKinds, choice.tones),
  };
}

/** `choice` with the announcements and tones of `events` all switched on
 * or all off; the rest stays. */
export function switchEvents(
  choice: SoundChoice,
  events: readonly SoundEvent[],
  on: boolean,
): SoundChoice {
  const says = saysOf(events);
  const tones = tonesOf(events);
  return {
    say: on ? sayFrom([...choice.say, ...says]) : choice.say.filter((kind) => !says.includes(kind)),
    tones: on
      ? tonesFrom([...choice.tones, ...tones])
      : choice.tones.filter((kind) => !tones.includes(kind)),
  };
}

/** What a switch over all announcements or all tones sets: all, none or the
 * defaults. */
export type BulkChoice = 'all' | 'none' | 'default';

/** The announcements after switching all of them to `bulk`. */
export function bulkSay(bulk: BulkChoice): SayKind[] {
  return bulk === 'all' ? [...sayKinds] : bulk === 'none' ? [] : sayFrom(defaultSay);
}

/** The tones after switching all of them to `bulk`. */
export function bulkTones(bulk: BulkChoice): ToneKind[] {
  return bulk === 'all' ? [...toneKinds] : bulk === 'none' ? [] : tonesFrom(defaultTones);
}
