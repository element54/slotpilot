// The side menu of race control: pages grouped by who may open them.

import type { Role } from './api'
import { can, type Action } from './permissions'

/** A page of the race control app. */
export type Page =
  | 'race'
  | 'results'
  | 'roster'
  | 'race_profiles'
  | 'track_profiles'
  | 'users'
  | 'track_test'
  | 'connector_test'
  | 'account'
  | 'login'

export type Section = 'public' | 'race_control' | 'admin'

/** A menu entry: a page of this app, or a link to another one. */
export type Entry = { page: Page } | { href: string }

export interface MenuSection {
  section: Section
  entries: Entry[]
}

/** The action each page needs; `null`: anyone. */
const pageNeeds: Record<Exclude<Page, 'account' | 'login'>, Action | null> = {
  race: null,
  results: null,
  roster: 'manage_roster',
  race_profiles: 'edit_race_profiles',
  track_profiles: 'edit_track_profiles',
  users: 'manage_users',
  track_test: 'test_wiring',
  connector_test: 'test_wiring',
}

const layout: { section: Section; entries: Entry[] }[] = [
  { section: 'public', entries: [{ page: 'race' }, { page: 'results' }, { href: '?view' }] },
  { section: 'race_control', entries: [{ page: 'roster' }, { page: 'race_profiles' }] },
  {
    section: 'admin',
    entries: [
      { page: 'track_profiles' },
      { page: 'users' },
      { page: 'track_test' },
      { page: 'connector_test' },
    ],
  },
]

/** Whether a user with `role` (`null`: not logged in) may open `page`. */
export function pageAllowed(page: Page, role: Role | null): boolean {
  if (page === 'login') return role === null
  if (page === 'account') return role !== null
  const need = pageNeeds[page]
  return need === null || can(role, need)
}

/** The menu for `role`: public, race control, admin, each only with the
 * entries the role may open, and without empty sections. */
export function menuFor(role: Role | null): MenuSection[] {
  return layout
    .map(({ section, entries }) => ({
      section,
      entries: entries.filter((entry) => !('page' in entry) || pageAllowed(entry.page, role)),
    }))
    .filter((section) => section.entries.length > 0)
}

/** Whether the menu starts open: as this browser left it (`stored`), else
 * open on wide screens only. */
export function initialMenuOpen(stored: string | null, wide: boolean): boolean {
  if (stored === 'open') return true
  if (stored === 'closed') return false
  return wide
}
