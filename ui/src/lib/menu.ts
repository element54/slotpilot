// The side menu of race control and the race views: pages grouped by who
// may open them, and the race views.

import type { Role } from './api'
import { can, type Action } from './permissions'
import { CHOOSER_URL, designs, type Design } from './views/route'

/** The pages of the race control app. */
export const pages = [
  'race',
  'results',
  'log',
  'analysis',
  'drivers',
  'cars',
  'race_profiles',
  'track_profiles',
  'users',
  'track_test',
  'connector_test',
  'backup',
  'login_settings',
  'browser_settings',
  'speech_settings',
  'account',
  'login',
] as const
export type Page = (typeof pages)[number]

export type Section = 'public' | 'views' | 'race_control' | 'admin'

/** A group of entries within a section. */
export type Group = 'settings' | 'tools'

/** What can be folded away in the menu: a section or a group. */
export type Fold = Section | Group

/** A menu entry: a page of race control, a race view, or another link. */
export type Entry = { page: Page } | { view: Design } | { href: string }

/** An item of a section: an entry, or a group of entries. */
export type Item = Entry | { group: Group; entries: Entry[] }

export interface MenuSection {
  section: Section
  items: Item[]
}

/** The action each page needs; `null`: anyone. */
const pageNeeds: Record<Exclude<Page, 'account' | 'login'>, Action | null> = {
  race: null,
  results: null,
  log: null,
  analysis: null,
  drivers: 'manage_roster',
  cars: 'manage_roster',
  race_profiles: 'edit_race_profiles',
  track_profiles: 'edit_track_profiles',
  users: 'manage_users',
  track_test: 'test_wiring',
  connector_test: 'test_wiring',
  backup: 'manage_backups',
  login_settings: 'manage_settings',
  browser_settings: 'manage_settings',
  speech_settings: 'manage_settings',
}

const layout: MenuSection[] = [
  { section: 'public', items: [{ page: 'race' }, { page: 'results' }, { page: 'log' }] },
  { section: 'views', items: [{ href: CHOOSER_URL }, ...designs.map((view) => ({ view }))] },
  {
    section: 'race_control',
    items: [{ page: 'drivers' }, { page: 'cars' }, { page: 'race_profiles' }],
  },
  {
    section: 'admin',
    items: [
      { page: 'track_profiles' },
      { page: 'users' },
      {
        group: 'settings',
        entries: [
          { page: 'login_settings' },
          { page: 'browser_settings' },
          { page: 'speech_settings' },
        ],
      },
      {
        group: 'tools',
        entries: [{ page: 'track_test' }, { page: 'connector_test' }, { page: 'backup' }],
      },
    ],
  },
]

/** The sections and groups folded away until this browser opens them. */
const foldedByDefault: readonly Fold[] = ['views', 'admin', 'settings', 'tools']

/** Whether a user with `role` (`null`: not logged in) may open `page`. */
export function pageAllowed(page: Page, role: Role | null): boolean {
  if (page === 'login') return role === null
  if (page === 'account') return role !== null
  const need = pageNeeds[page]
  return need === null || can(role, need)
}

/** The menu for `role`: public, views, race control, admin, each only with the
 * entries the role may open, and without empty sections or groups. */
export function menuFor(role: Role | null): MenuSection[] {
  const allowed = (entry: Entry) => !('page' in entry) || pageAllowed(entry.page, role)
  return layout
    .map(({ section, items }) => ({
      section,
      items: items
        .map((item) =>
          'group' in item ? { group: item.group, entries: item.entries.filter(allowed) } : item,
        )
        .filter((item) => ('group' in item ? item.entries.length > 0 : allowed(item))),
    }))
    .filter((section) => section.items.length > 0)
}

/** The folds this browser opened (`true`) or closed (`false`), as stored
 * by `storeFold`; anything unreadable counts as never touched. */
export function parseFolds(stored: string | null): Partial<Record<Fold, boolean>> {
  try {
    const value: unknown = JSON.parse(stored ?? '')
    if (typeof value !== 'object' || value === null || Array.isArray(value)) return {}
    return Object.fromEntries(
      Object.entries(value).filter(([, open]) => typeof open === 'boolean'),
    ) as Partial<Record<Fold, boolean>>
  } catch {
    return {}
  }
}

/** `folds` with `fold` opened or closed, to keep in this browser. */
export function storeFold(
  folds: Partial<Record<Fold, boolean>>,
  fold: Fold,
  open: boolean,
): string {
  return JSON.stringify({ ...folds, [fold]: open })
}

/** Whether `fold` starts open: always if it holds the page shown, else as
 * this browser left it, else as by default (views, admin, settings and
 * tools folded). */
export function foldOpen(
  fold: Fold,
  folds: Partial<Record<Fold, boolean>>,
  holdsCurrent: boolean,
): boolean {
  return holdsCurrent || (folds[fold] ?? !foldedByDefault.includes(fold))
}

/** The entries of `items`, those in groups included. */
export function entriesOf(items: Item[]): Entry[] {
  return items.flatMap((item) => ('group' in item ? item.entries : [item]))
}

/** Whether the menu starts open: as this browser left it (`stored`), else
 * open on wide screens only. */
export function initialMenuOpen(stored: string | null, wide: boolean): boolean {
  if (stored === 'open') return true
  if (stored === 'closed') return false
  return wide
}

/** The path of each page of race control. */
const paths: Record<Page, string> = {
  race: '/',
  results: '/results',
  log: '/log',
  analysis: '/analysis',
  drivers: '/drivers',
  cars: '/cars',
  race_profiles: '/race-profiles',
  track_profiles: '/track-profiles',
  users: '/users',
  track_test: '/track-test',
  connector_test: '/connector-test',
  backup: '/backup',
  login_settings: '/login-settings',
  browser_settings: '/browser-settings',
  speech_settings: '/speech-settings',
  account: '/account',
  login: '/login',
}

/** The pages that are a table over the whole width (`DataTable.svelte`);
 * the others keep a readable width. */
const widePages: readonly Page[] = [
  'log',
  'analysis',
  'drivers',
  'cars',
  'race_profiles',
  'track_profiles',
  'users',
  'speech_settings',
]

/** Whether `page` uses the whole width of the window. */
export function isWidePage(page: Page): boolean {
  return widePages.includes(page)
}

/** The address of a page of race control. */
export function pageUrl(page: Page): string {
  return paths[page]
}

/** The page of race control at `pathname`; anything else opens the race. */
export function pageFromPath(pathname: string): Page {
  const path = pathname.length > 1 ? pathname.replace(/\/+$/, '') : pathname
  return pages.find((page) => paths[page] === path) ?? 'race'
}
