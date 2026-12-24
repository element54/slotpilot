// What a role may do in the UI. The service checks the same on its side
// (crates/slotpilot-server/src/): `required_role` in app/commands.rs for race control's
// commands over the WebSocket and `POST /api/commands` (command_api.rs), the
// user and login settings endpoints in api.rs, the API token endpoints in
// token_api.rs (administrators, logged in as a user), roster_api.rs (drivers,
// cars, teams), preset_api.rs, `EDIT_ROLE` in profile_api.rs, result_api.rs,
// series_api.rs, evening_api.rs, signup_api.rs, diag_api.rs, controller_api.rs, backup_api.rs, data_import_api/, service_api.rs, browser.rs,
// display_address.rs, slideshow_api.rs, speech_settings_api.rs, voice_api.rs,
// command_log_api.rs and lap_log_api.rs.

import type { Me, Role } from './api';

export type Action =
  /** Start, pause, resume, end, discard and restart races. */
  | 'control_race'
  /** Choose and reload track and race profiles before the start. */
  | 'choose_profiles'
  /** Trigger simulated passes. */
  | 'simulate'
  | 'manage_users'
  /** Make and revoke API tokens for programs. */
  | 'manage_tokens'
  /** Manage drivers and cars and assign them to lanes before the start. */
  | 'manage_roster'
  /** See all profiles, and create, change and delete race profiles. */
  | 'edit_race_profiles'
  /** Create, change and delete track profiles: they describe the hardware. */
  | 'edit_track_profiles'
  /** Create, change, close and delete race series, plan their rounds,
   * assign results to them and import results of other installations;
   * everyone may read them. */
  | 'manage_series'
  /** Keep templates of race evenings, begin an evening, skip and repeat
   * its sections, finish and delete it; everyone may read them. */
  | 'manage_evenings'
  /** Delete saved results; everyone may view and export them. */
  | 'delete_results'
  /** Keep the texts of certificates with a saved result and remember the
   * design printed; everyone may print certificates. */
  | 'edit_certificates'
  /** Give and take back penalties, during a run and in saved results. */
  | 'give_penalties'
  /** Correct laps and lap times and take corrections back. */
  | 'correct_laps'
  /** Read who gave which command of race control. */
  | 'view_command_log'
  /** Read the lap log: every lap driven, with who drove it when. */
  | 'view_lap_log'
  /** Delete a period from the lap log for good. */
  | 'delete_laps'
  /** Test the wiring of the track and connectors to track controllers. */
  | 'test_wiring'
  /** The controller page: see the OSRP devices (of the chosen track
   * profile and others found), change their settings, restart them, set,
   * show and clear their keys, update their firmware, restart them into
   * their bootloader; changes in setup only. */
  | 'manage_controller'
  /** Download a backup of everything and restore one. */
  | 'manage_backups'
  /** Import the data of another race program and take imports back. */
  | 'import_data'
  /** See how the service runs and its log, restart and stop it. */
  | 'manage_service'
  /** Change the settings of browsers, of the speech output and of how
   * long the log of commands is kept. */
  | 'manage_settings'
  /** Send the announcements the service prepares ahead. */
  | 'prepare_speech'
  /** Save, change and delete presets of race views; anyone may list and
   * open them. */
  | 'manage_presets'
  /** Open and close the guests' sign-up and accept, merge or reject their
   * sign-ups; the Wi-Fi beside it is a setting (`manage_settings`). */
  | 'manage_signups'
  /** Choose the slides of the race views' slide show, their order and
   * times, and add and remove its own images; everyone sees it. */
  | 'manage_slideshow'
  /** Name a run as it starts and rename it later. */
  | 'name_runs'
  /** Play a saved run on every race view and steer it; any display may
   * replay one for itself. */
  | 'replay_all'
  /** Stop all lanes at once; anyone may, also without a login. */
  | 'call_chaos';

const rank: Record<Role, number> = { race_control: 1, admin: 2 };

/** The least role for each action; `null`: anyone. */
const needs: Record<Action, Role | null> = {
  control_race: 'race_control',
  choose_profiles: 'race_control',
  simulate: 'race_control',
  manage_users: 'admin',
  manage_tokens: 'admin',
  manage_roster: 'race_control',
  edit_race_profiles: 'race_control',
  edit_track_profiles: 'admin',
  manage_series: 'race_control',
  manage_evenings: 'race_control',
  delete_results: 'race_control',
  edit_certificates: 'race_control',
  give_penalties: 'race_control',
  correct_laps: 'race_control',
  view_command_log: 'race_control',
  view_lap_log: 'race_control',
  delete_laps: 'admin',
  test_wiring: 'admin',
  manage_controller: 'admin',
  manage_backups: 'admin',
  import_data: 'admin',
  manage_service: 'admin',
  manage_settings: 'admin',
  prepare_speech: 'race_control',
  manage_presets: 'race_control',
  manage_slideshow: 'race_control',
  manage_signups: 'race_control',
  name_runs: 'race_control',
  replay_all: 'race_control',
  call_chaos: null,
};

/** Whether a user with `role` (`null`: not logged in) may do `action`. */
export function can(role: Role | null, action: Action): boolean {
  const need = needs[action];
  if (need === null) return true;
  return role !== null && rank[role] >= rank[need];
}

/** Whether `to` has fewer rights than `from`. */
export function lowers(from: Role, to: Role): boolean {
  return rank[to] < rank[from];
}

/** The role of the logged-in user; without a login race control's while
 * it is open to everyone, else `null`. */
export function roleOf(me: Me | null): Role | null {
  if (me?.state === 'logged_in') return me.user.role;
  if (me?.state === 'logged_out' && me.open_race_control) return 'race_control';
  return null;
}
