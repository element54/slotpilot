// The side menu of race control and the race views: pages grouped by who
// may open them, and the race views.

import type { Role } from './api'
import { can, type Action } from './permissions'
import { designs, type Design } from './views/route'

/** The pages of the race control app. */
export const pages = [
  'race',
  'results',
  'log',
  'roster',
  'race_profiles',
  'track_profiles',
  'users',
  'track_test',
  'connector_test',
  'backup',
  'account',
  'login',
] as const
export type Page = (typeof pages)[number]

export type Section = 'public' | 'views' | 'race_control' | 'admin'

/** A menu entry: a page of race control, a race view, or another link. */
export type Entry = { page: Page } | { view: Design } | { href: string }

export interface MenuSection {
  section: Section
  entries: Entry[]
}

/** The action each page needs; `null`: anyone. */
const pageNeeds: Record<Exclude<Page, 'account' | 'login'>, Action | null> = {
  race: null,
  results: null,
  log: null,
  roster: 'manage_roster',
  race_profiles: 'edit_race_profiles',
  track_profiles: 'edit_track_profiles',
  users: 'manage_users',
  track_test: 'test_wiring',
  connector_test: 'test_wiring',
  backup: 'manage_backups',
}

const layout: { section: Section; entries: Entry[] }[] = [
  { section: 'public', entries: [{ page: 'race' }, { page: 'results' }, { page: 'log' }] },
  { section: 'views', entries: [{ href: '?view' }, ...designs.map((view) => ({ view }))] },
  { section: 'race_control', entries: [{ page: 'roster' }, { page: 'race_profiles' }] },
  {
    section: 'admin',
    entries: [
      { page: 'track_profiles' },
      { page: 'users' },
      { page: 'track_test' },
      { page: 'connector_test' },
      { page: 'backup' },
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

/** The menu for `role`: public, views, race control, admin, each only with the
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

/** The address of a page of race control, relative to the current one. */
export function pageUrl(page: Page): string {
  return page === 'race' ? './' : `?page=${page}`
}

/** The page of race control that the query string `search` opens. */
export function pageFromSearch(search: string): Page {
  const page = new URLSearchParams(search).get('page')
  return (pages as readonly (string | null)[]).includes(page) ? (page as Page) : 'race'
}
