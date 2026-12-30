// Announcements the service prepares ahead: race control works out every
// announcement without a time for the drivers on the track, in every
// language of the UI, and sends the list; the service speaks them in the
// background (see `speech_prepare.rs`). Announcements with a lap time are
// said once and asked for with `once`, so they stay out of the cache.

import type { PrepareItem } from './api';
import { languages, translate, type MessageKey, type Params } from './i18n';
import { laneSpokenLabel } from './lanes';
import type { Announcement, Lane, SessionKind, SpeechSettings } from './protocol';
import { hasShortForm, spokenText } from './speech';
import { START_REFUSALS } from './startButtons';

/** Whether a display says `event` only once: it holds a lap time, unless
 * it is spoken short. */
export function saidOnce(event: Announcement, short: boolean): boolean {
  switch (event.kind) {
    case 'lap_completed':
      return true;
    case 'fastest_lap':
    case 'personal_best':
    case 'track_record':
    case 'top_speed':
    case 'pit_stop':
      return !short;
    case 'best_start':
      return true;
    default:
      return false;
  }
}

/** What only some races or tracks have. `tireReminders`: the tire levels
 * drivers are reminded at, `null` without tire wear. */
export interface Simulation {
  tireReminders: number[] | null;
  rain: boolean;
  /** A knock-out race is under way. */
  knockout?: boolean;
  /** The lanes of each chaos button that several share. */
  sharedChaos?: number[][];
}

const NO_SIMULATION: Simulation = { tireReminders: null, rain: false };

/** The events worth preparing for `lanes` (indexes) out of `count`, with
 * the tank levels drivers are reminded at, and what else `simulation` has. */
function events(
  lanes: number[],
  count: number,
  reminders: number[],
  simulation: Simulation,
): Announcement[] {
  const tires = simulation.tireReminders;
  const general: Announcement[] = [
    { kind: 'to_start_positions' },
    { kind: 'race_started' },
    { kind: 'race_restarted' },
    { kind: 'race_paused' },
    { kind: 'race_resumed' },
    { kind: 'race_discarded' },
    { kind: 'time_up' },
    { kind: 'race_over', winner: null },
    { kind: 'chaos_called', lane: null },
    { kind: 'connection_lost' },
    ...START_REFUSALS.map((reason): Announcement => ({ kind: 'start_refused', reason })),
    { kind: 'heat_over', heat: 1 },
    { kind: 'heat_discarded', heat: 1 },
    { kind: 'qualifying_group_over', group: 1, leader: null },
    ...(simulation.sharedChaos ?? []).map((lanes): Announcement => ({
      kind: 'chaos_called',
      lane: lanes[0],
      lanes,
    })),
    ...(simulation.rain ? ([{ kind: 'rain_started' }, { kind: 'rain_stopped' }] as const) : []),
  ];
  const perLane = lanes.flatMap((lane): Announcement[] => [
    { kind: 'race_over', winner: lane },
    { kind: 'lead_change', lane },
    { kind: 'final_lap', lane },
    ...reminders.map((percent): Announcement => ({ kind: 'fuel_low', lane, percent })),
    { kind: 'fuel_empty', lane },
    ...(tires === null
      ? []
      : [
          ...tires.map((percent): Announcement => ({ kind: 'tires_low', lane, percent })),
          { kind: 'tires_worn', lane } as const,
          { kind: 'tires_changed', lane, rain: false } as const,
          { kind: 'tires_changed', lane, rain: true } as const,
        ]),
    { kind: 'stop_and_go_served', lane },
    ...(simulation.knockout === true
      ? ([
          { kind: 'knockout_warning', lane },
          { kind: 'knocked_out', lane },
        ] as const)
      : []),
    { kind: 'lane_go', lane },
    { kind: 'false_start', lane, aborted: false },
    { kind: 'false_start', lane, aborted: true },
    { kind: 'false_start_restart' },
    { kind: 'chaos_called', lane },
    { kind: 'fastest_lap', lane, time_ms: 0 },
    { kind: 'personal_best', lane, time_ms: 0 },
    { kind: 'track_record', lane, time_ms: 0 },
    { kind: 'top_speed', lane, speed_mm_s: 0, scale: null },
    { kind: 'pit_stop', lane, stood_ms: 0 },
    { kind: 'penalty', lane, penalty: { kind: 'disqualified' } },
    ...Array.from({ length: count }, (_, i): Announcement => ({
      kind: 'finished',
      lane,
      position: i + 1,
    })),
    ...Array.from({ length: count }, (_, i): Announcement => ({
      kind: 'qualifying_run_over',
      lane,
      position: i + 1,
    })),
  ]);
  return [...general, ...perLane];
}

/** Whether `event` is said the same every time in the form chosen: no
 * time, and for events with a short form, either that or
 * a position or tank level. */
function fixed(event: Announcement, short: boolean): boolean {
  if (hasShortForm(event.kind)) {
    if (short) {
      // One short text for every position or heat.
      return !(
        ('position' in event && event.position > 1) ||
        ('heat' in event && event.heat > 1) ||
        ('group' in event && event.group > 1)
      );
    }
    return ['finished', 'qualifying_run_over', 'fuel_low', 'tires_low'].includes(event.kind);
  }
  return true;
}

/** What race control asks the service to prepare: the announcements
 * without times for the lanes with a driver, as `session` says them, in
 * every language of the UI; none while speech or preparing is off. Who
 * speaks them, the service finds in the speech table. */
export function prepareItems(
  lanes: Lane[],
  session: SessionKind,
  speech: SpeechSettings,
  fuelReminders: number[],
  simulation: Simulation = NO_SIMULATION,
): PrepareItem[] {
  if (!speech.prepare || !speech.speak) return [];
  const driven = lanes.flatMap((lane, index) => (lane.driver === null ? [] : [index]));
  const wanted = events(driven, lanes.length, fuelReminders, simulation).filter((event) => {
    if (speech.muted.includes(event.kind)) return false;
    return fixed(event, speech.short.includes(event.kind));
  });
  const items: PrepareItem[] = [];
  for (const language of languages) {
    const t = (key: MessageKey, params?: Params) => translate(language, key, params);
    const name = (lane: number) => laneSpokenLabel(lanes, lane, t);
    const seen = new Set<string>();
    for (const event of wanted) {
      const short = speech.short.includes(event.kind);
      if (saidOnce(event, short)) continue;
      const text = spokenText(event, name, t, language, session, short);
      if (text === null || seen.has(text)) continue;
      seen.add(text);
      items.push({ language, text });
    }
  }
  return items;
}

/** Sends the list to prepare once it has not changed for `delay` ms, and
 * only if it differs from what was sent last. */
export class PrepareSender {
  #send: (items: PrepareItem[]) => Promise<void>;
  #delay: number;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #sent: string | null = null;

  constructor(send: (items: PrepareItem[]) => Promise<void>, delay = 2_000) {
    this.#send = send;
    this.#delay = delay;
  }

  update(items: PrepareItem[]) {
    const json = JSON.stringify(items);
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
    if (json === this.#sent) return;
    this.#timer = setTimeout(() => {
      this.#timer = null;
      this.#sent = json;
      this.#send(items).catch(() => {
        // Sent again with the next change.
        if (this.#sent === json) this.#sent = null;
      });
    }, this.#delay);
  }

  stop() {
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
  }
}
