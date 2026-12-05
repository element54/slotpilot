// What a role may do in the UI. The service checks the same on its side:
// see `required_role` in crates/slotpilot-server/src/app.rs and the user
// endpoints in api.rs.

import type { Me, Role } from './api'

export type Action =
  /** Start, pause, resume, end, discard and restart races. */
  | 'control_race'
  /** Choose and reload track and race profiles before the start. */
  | 'choose_profiles'
  /** Trigger simulated passes. */
  | 'simulate'
  | 'manage_users'
  /** Manage drivers and cars and assign them to lanes before the start. */
  | 'manage_roster'

const rank: Record<Role, number> = { race_control: 1, admin: 2 }

const needs: Record<Action, Role> = {
  control_race: 'race_control',
  choose_profiles: 'race_control',
  simulate: 'race_control',
  manage_users: 'admin',
  manage_roster: 'race_control',
}

/** Whether a user with `role` (`null`: not logged in) may do `action`. */
export function can(role: Role | null, action: Action): boolean {
  return role !== null && rank[role] >= rank[needs[action]]
}

/** The role of the logged-in user, else `null`. */
export function roleOf(me: Me | null): Role | null {
  return me?.state === 'logged_in' ? me.user.role : null
}
