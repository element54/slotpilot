// What a role may do in the UI. The service checks the same on its side
// (crates/slotpilot-server/src/): `required_role` in app.rs for race control's
// commands over the WebSocket and `POST /api/commands` (command_api.rs), the
// user and login settings endpoints in api.rs, the API token endpoints in
// token_api.rs (administrators, logged in as a user), roster_api.rs (drivers,
// cars, teams), preset_api.rs, `EDIT_ROLE` in profile_api.rs, result_api.rs,
// diag_api.rs, controller_api.rs, backup_api.rs, browser.rs,
// speech_settings_api.rs and voice_api.rs.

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
  /** Delete saved results; everyone may view and export them. */
  | 'delete_results'
  /** Keep the texts of certificates with a saved result and remember the
   * design printed; everyone may print certificates. */
  | 'edit_certificates'
  /** Give and take back penalties, during a run and in saved results. */
  | 'give_penalties'
  /** Correct laps and lap times and take corrections back. */
  | 'correct_laps'
  /** Test the wiring of the track and connectors to track controllers. */
  | 'test_wiring'
  /** See the OSRP device of the chosen track profile and its settings. */
  | 'view_controller'
  /** Change the device's settings it does not protect with its key, in
   * setup; protected ones need the key (not yet supported). */
  | 'change_controller_settings'
  /** Restart the device, in setup. */
  | 'restart_controller'
  /** Set, show and clear the device's key, update its firmware, restart it
   * into its bootloader, and change the settings it protects with its
   * key; in setup. */
  | 'manage_controller_keys'
  /** Download a backup of everything and restore one. */
  | 'manage_backups'
  /** Change the settings of browsers and of the speech output. */
  | 'manage_settings'
  /** Send the announcements the service prepares ahead. */
  | 'prepare_speech'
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
  delete_results: 'race_control',
  edit_certificates: 'race_control',
  give_penalties: 'race_control',
  correct_laps: 'race_control',
  test_wiring: 'admin',
  view_controller: 'race_control',
  change_controller_settings: 'race_control',
  restart_controller: 'admin',
  manage_controller_keys: 'admin',
  manage_backups: 'admin',
  manage_settings: 'admin',
  prepare_speech: 'race_control',
  call_chaos: null,
};

/** Whether a user with `role` (`null`: not logged in) may do `action`. */
export function can(role: Role | null, action: Action): boolean {
  const need = needs[action];
  if (need === null) return true;
  return role !== null && rank[role] >= rank[need];
}

/** The role of the logged-in user, else `null`. */
export function roleOf(me: Me | null): Role | null {
  return me?.state === 'logged_in' ? me.user.role : null;
}
