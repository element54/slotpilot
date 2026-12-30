// Which spoken race events a newer one makes needless while they still
// wait to be played: a newer best lap, a newer lead, a newer warning of an
// empty tank, a resume after a pause, the end of the run after its lap news,
// newer news of the tires or the weather.

import type { Announcement } from '../protocol';
import { eventLane } from './events';

/** News of a single lap or of the start, worth nothing once the run is over. */
const lapNews: readonly Announcement['kind'][] = [
  'best_start',
  'lap_completed',
  'personal_best',
  'fastest_lap',
  'track_record',
  'top_speed',
  'pit_stop',
  'lead_change',
  'final_lap',
  'fuel_low',
  'fuel_empty',
  'tires_low',
  'tires_worn',
  'tires_changed',
  'knockout_warning',
];

/** What the weather is announced as. */
const weather: readonly Announcement['kind'][] = [
  'rain_coming',
  'rain_ending',
  'rain_started',
  'rain_stopped',
];

/** What a pause is announced as. */
const pauses: readonly Announcement['kind'][] = ['race_paused', 'chaos_called', 'connection_lost'];

/** Whether `newer` makes `older`, still waiting, needless to say. */
export function supersedes(newer: Announcement, older: Announcement): boolean {
  const sameLane = eventLane(newer) !== null && eventLane(newer) === eventLane(older);
  switch (newer.kind) {
    case 'fastest_lap':
      return older.kind === 'fastest_lap' || (older.kind === 'personal_best' && sameLane);
    case 'track_record':
      return (
        older.kind === 'track_record' ||
        older.kind === 'fastest_lap' ||
        (older.kind === 'personal_best' && sameLane)
      );
    case 'personal_best':
    case 'lap_completed':
      return older.kind === newer.kind && sameLane;
    case 'top_speed':
      return older.kind === 'top_speed';
    case 'pit_stop':
      return false;
    case 'driver_change':
      return (
        (older.kind === 'driver_change' ||
          older.kind === 'driver_change_soon' ||
          older.kind === 'driver_change_due') &&
        sameLane
      );
    case 'driver_change_soon':
      return older.kind === 'driver_change_soon' && sameLane;
    case 'driver_change_due':
      return (
        (older.kind === 'driver_change_soon' || older.kind === 'driver_change_due') && sameLane
      );
    case 'driver_change_rule':
      return false;
    case 'lead_change':
      return older.kind === 'lead_change';
    case 'fuel_low':
      return older.kind === 'fuel_low' && sameLane;
    case 'fuel_empty':
      // Comes again at every lap until the car has refuelled.
      return (older.kind === 'fuel_low' || older.kind === 'fuel_empty') && sameLane;
    case 'tires_low':
      return older.kind === 'tires_low' && sameLane;
    case 'tires_worn':
      return older.kind === 'tires_low' && sameLane;
    case 'tires_changed':
      return (older.kind === 'tires_low' || older.kind === 'tires_worn') && sameLane;
    case 'rain_coming':
    case 'rain_ending':
    case 'rain_started':
    case 'rain_stopped':
      // The weather as it is now says all that is left to say.
      return weather.includes(older.kind);
    case 'finished':
      return older.kind === 'final_lap' && sameLane;
    case 'knockout_warning':
      // A section's warning is old news once the next one is warned of.
      return older.kind === 'knockout_warning';
    case 'knocked_out':
      // Whoever was warned of is out now.
      return older.kind === 'knockout_warning';
    case 'race_resumed':
      return pauses.includes(older.kind);
    case 'race_paused':
    case 'chaos_called':
    case 'connection_lost':
      return older.kind === 'race_resumed';
    case 'race_discarded':
    case 'heat_discarded':
      return true;
    case 'all_ready':
      // Said again only after someone was not ready any more.
      return older.kind === 'all_ready';
    case 'start_refused':
      // Only the latest press is worth telling about.
      return older.kind === 'start_refused';
    case 'race_over':
    case 'heat_over':
    case 'qualifying_group_over':
    case 'meeting_over':
      return lapNews.includes(older.kind);
    case 'to_start_positions':
    case 'race_started':
    case 'lane_go':
    case 'best_start':
    case 'race_restarted':
    case 'time_up':
    case 'final_lap':
    case 'false_start':
    case 'false_start_restart':
    case 'penalty':
    case 'stop_and_go_served':
    case 'qualifying_run_over':
      return false;
  }
}
