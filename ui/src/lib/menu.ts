// The side menu of race control and the race views: pages in sections by
// who may open them, within a section in groups by task, and the displays:
// the presets marked for the menu (`menuPresets.svelte.ts`).

import type { Preset, Role } from './api';
import { menuPresets } from './menuPresets.svelte';
import { can, type Action } from './permissions';
import { CHOOSER_URL, presetUrl } from './views/route';

/** The pages of the race control app. */
export const pages = [
  'race',
  'results',
  'records',
  'statistics',
  'race_days',
  'log',
  'analysis',
  'drivers',
  'teams',
  'cars',
  'signups',
  'race_profiles',
  'slideshow',
  'lap_log',
  'command_log',
  'track_profiles',
  'osrp_devices',
  'users',
  'api_tokens',
  'extensions',
  'track_test',
  'connector_test',
  'backup',
  'data_import',
  'service',
  'login_settings',
  'browser_settings',
  'network_settings',
  'speech_settings',
  'result_settings',
  'view_chooser',
  'about',
  'account',
  'login',
] as const;
export type Page = (typeof pages)[number];

const sectionNames = ['public', 'views', 'race_control', 'admin'] as const;
type Section = (typeof sectionNames)[number];

/** The groups of entries within the sections, by task. */
const groupNames = [
  'evaluation',
  'competitions',
  'track_devices',
  'access',
  'output',
  'system',
] as const;
type Group = (typeof groupNames)[number];

/** What can be folded away in the menu: a section or a group. */
export type Fold = Section | Group;

const folds: readonly string[] = [...sectionNames, ...groupNames];

/** A menu entry: a page of the app or a preset of a race view. */
export type Entry = { page: Page } | { preset: Preset };

/** An item of a section: an entry, or a group of entries. */
export type Item = Entry | { group: Group; entries: Entry[] };

interface MenuSection {
  section: Section;
  items: Item[];
}

/** The action each page needs; `null`: anyone. */
const pageNeeds: Record<Exclude<Page, 'account' | 'login'>, Action | null> = {
  race: null,
  results: null,
  records: null,
  statistics: null,
  race_days: null,
  log: null,
  analysis: null,
  drivers: 'manage_roster',
  teams: 'manage_roster',
  cars: 'manage_roster',
  signups: 'manage_signups',
  race_profiles: 'edit_race_profiles',
  slideshow: 'manage_slideshow',
  lap_log: 'view_lap_log',
  command_log: 'view_command_log',
  track_profiles: 'edit_track_profiles',
  osrp_devices: 'manage_controller',
  users: 'manage_users',
  api_tokens: 'manage_tokens',
  extensions: 'manage_settings',
  track_test: 'test_wiring',
  connector_test: 'test_wiring',
  backup: 'manage_backups',
  data_import: 'import_data',
  service: 'manage_service',
  login_settings: 'manage_settings',
  browser_settings: 'manage_settings',
  network_settings: 'manage_settings',
  speech_settings: 'manage_settings',
  result_settings: 'manage_settings',
  view_chooser: null,
  about: null,
};

/** The sections of the menu; the items of the displays are the presets
 * marked for the menu, put in by `sections`. In each section the loose
 * entries come first, then the groups, so an entry after a group never
 * looks as if it belonged to it. */
const layout: MenuSection[] = [
  {
    section: 'public',
    items: [
      { page: 'race' },
      { page: 'view_chooser' },
      {
        group: 'evaluation',
        entries: [
          { page: 'results' },
          { page: 'records' },
          { page: 'statistics' },
          { page: 'log' },
        ],
      },
      { group: 'competitions', entries: [{ page: 'race_days' }] },
    ],
  },
  { section: 'views', items: [] },
  {
    section: 'race_control',
    items: [
      { page: 'drivers' },
      { page: 'teams' },
      { page: 'cars' },
      { page: 'signups' },
      { page: 'race_profiles' },
      { page: 'slideshow' },
      { page: 'lap_log' },
      { page: 'command_log' },
    ],
  },
  {
    section: 'admin',
    items: [
      {
        group: 'track_devices',
        entries: [
          { page: 'track_profiles' },
          { page: 'osrp_devices' },
          { page: 'track_test' },
          { page: 'connector_test' },
        ],
      },
      {
        group: 'access',
        entries: [{ page: 'users' }, { page: 'login_settings' }, { page: 'api_tokens' }],
      },
      {
        group: 'output',
        entries: [{ page: 'extensions' }, { page: 'result_settings' }, { page: 'speech_settings' }],
      },
      {
        group: 'system',
        entries: [
          { page: 'network_settings' },
          { page: 'browser_settings' },
          { page: 'backup' },
          { page: 'data_import' },
          { page: 'service' },
        ],
      },
    ],
  },
];

/** The sections with the presets marked for the menu as they are now, by
 * name. It reads them as state, so a menu drawn from it follows a change. */
function sections(): MenuSection[] {
  return layout.map(({ section, items }) =>
    section === 'views'
      ? { section, items: [...items, ...menuPresets.shown.map((preset) => ({ preset }))] }
      : { section, items },
  );
}

/** The entry below all sections, for everyone. */
export const lastEntry: Entry = { page: 'about' };

/** The sections and groups folded away until this browser opens them: the
 * displays, admin and its groups; the groups of the public section stay
 * open, as everyone uses them. */
const foldedByDefault: readonly Fold[] = [
  'views',
  'admin',
  'track_devices',
  'access',
  'output',
  'system',
];

/** Whether a user with `role` (`null`: none) may open `page`; `loggedIn`
 * tells a login from race control open to everyone without one, which
 * has race control's role but may still log in and has no account. */
export function pageAllowed(page: Page, role: Role | null, loggedIn = role !== null): boolean {
  if (page === 'login') return !loggedIn;
  if (page === 'account') return loggedIn;
  const need = pageNeeds[page];
  return need === null || can(role, need);
}

/** The menu for `role`: public, displays, race control, admin, each only
 * with the entries the role may open, and without empty sections or
 * groups: the displays show only with a preset marked for the menu. */
export function menuFor(role: Role | null, loggedIn = role !== null): MenuSection[] {
  const allowed = (entry: Entry) => !('page' in entry) || pageAllowed(entry.page, role, loggedIn);
  return sections()
    .map(({ section, items }) => ({
      section,
      items: items
        .map((item) =>
          'group' in item ? { group: item.group, entries: item.entries.filter(allowed) } : item,
        )
        .filter((item) => ('group' in item ? item.entries.length > 0 : allowed(item))),
    }))
    .filter((section) => section.items.length > 0);
}

/** The folds this browser opened (`true`) or closed (`false`), as stored
 * by `storeFold`; anything unreadable counts as never touched, and folds
 * the menu no longer has (such as the groups of older versions) are left
 * out, so storing a fold again drops them. */
export function parseFolds(stored: string | null): Partial<Record<Fold, boolean>> {
  try {
    const value: unknown = JSON.parse(stored ?? '');
    if (typeof value !== 'object' || value === null || Array.isArray(value)) return {};
    return Object.fromEntries(
      Object.entries(value).filter(
        ([fold, open]) => folds.includes(fold) && typeof open === 'boolean',
      ),
    ) as Partial<Record<Fold, boolean>>;
  } catch {
    return {};
  }
}

/** `folds` with `fold` opened or closed, to keep in this browser. */
export function storeFold(
  folds: Partial<Record<Fold, boolean>>,
  fold: Fold,
  open: boolean,
): string {
  return JSON.stringify({ ...folds, [fold]: open });
}

/** Whether `fold` starts open: always if it holds the page shown, else as
 * this browser left it, else as by default (`foldedByDefault`). */
export function foldOpen(
  fold: Fold,
  folds: Partial<Record<Fold, boolean>>,
  holdsCurrent: boolean,
): boolean {
  return holdsCurrent || (folds[fold] ?? !foldedByDefault.includes(fold));
}

/** The address an entry opens: the page's, or the preset's as the view
 * chooser opens it. */
export function entryUrl(entry: Entry): string {
  return 'page' in entry ? pageUrl(entry.page) : presetUrl(entry.preset.slug);
}

/** The entries of `items`, those in groups included. */
export function entriesOf(items: Item[]): Entry[] {
  return items.flatMap((item) => ('group' in item ? item.entries : [item]));
}

/** Whether the menu starts open: as this browser left it (`stored`), else
 * open only on a screen with `room` for it beside the page. */
export function initialMenuOpen(stored: string | null, room: boolean): boolean {
  if (stored === 'open') return true;
  if (stored === 'closed') return false;
  return room;
}

/** Where the menu does not start open: a narrow window, whose page it
 * covers, and a phone on its side, whose page it would leave little of. */
export const LITTLE_ROOM_FOR_MENU = '(max-width: 800px), (max-height: 500px)';

/** The path of each page of race control. */
const paths: Record<Page, string> = {
  race: '/',
  results: '/results',
  records: '/records',
  statistics: '/statistics',
  race_days: '/race-days',
  log: '/log',
  analysis: '/analysis',
  drivers: '/drivers',
  teams: '/teams',
  cars: '/cars',
  signups: '/signups',
  race_profiles: '/race-profiles',
  slideshow: '/slideshow',
  lap_log: '/lap-log',
  command_log: '/command-log',
  track_profiles: '/track-profiles',
  osrp_devices: '/osrp-devices',
  users: '/users',
  api_tokens: '/api-tokens',
  extensions: '/extensions',
  track_test: '/track-test',
  connector_test: '/connector-test',
  backup: '/backup',
  data_import: '/data-import',
  service: '/service',
  login_settings: '/login-settings',
  browser_settings: '/browser-settings',
  network_settings: '/network-settings',
  speech_settings: '/speech-settings',
  result_settings: '/result-settings',
  view_chooser: CHOOSER_URL,
  about: '/about',
  account: '/account',
  login: '/login',
};

/** The pages that are a table over the whole width (`DataTable.svelte`);
 * the others keep a readable width. */
const widePages: readonly Page[] = [
  'results',
  'records',
  'statistics',
  'race_days',
  'log',
  'analysis',
  'drivers',
  'teams',
  'cars',
  'race_profiles',
  'track_profiles',
  'lap_log',
  'command_log',
  'users',
  'api_tokens',
  'extensions',
  'speech_settings',
  'osrp_devices',
  'data_import',
];

/** Whether `page` uses the whole width of the window. */
export function isWidePage(page: Page): boolean {
  return widePages.includes(page);
}

/** What a list page shows instead of its table: a form for a new entry,
 * or an action on an existing one, named by its id. */
export type Editor = { kind: 'new' } | { kind: EditorAction; id: string };
type EditorAction =
  | 'edit'
  | 'copy'
  | 'password'
  | 'view'
  | 'start'
  | 'certificates'
  | 'manage'
  | 'import'
  | 'driver'
  | 'car'
  | 'team';

/** The tabs of a page that has tabs in its path, by page: the first
 * opens when the path names none. */
const pageTabs = {
  race_days: ['dates', 'series', 'plans'],
  extensions: ['installed', 'themes', 'certificates', 'layouts', 'plugins'],
} as const satisfies Partial<Record<Page, readonly string[]>>;

/** A tab of a page with tabs in its path. */
export type Tab = (typeof pageTabs)[keyof typeof pageTabs][number];

/** The tabs of the page of series and race days, in order. */
export const raceDayTabs = pageTabs.race_days;
export type RaceDayTab = (typeof raceDayTabs)[number];

/** The tabs of the extensions page, in order. */
export const extensionTabs = pageTabs.extensions;
export type ExtensionTab = (typeof extensionTabs)[number];

/** The forms of each tab besides `new`, as `editorActions` for pages. */
const tabActions: Record<Tab, readonly EditorAction[]> = {
  dates: ['view', 'start', 'edit', 'certificates'],
  // The package of a series: from the page of one, or at `new/import`.
  series: ['view', 'edit', 'certificates', 'import'],
  plans: ['edit'],
  // The packages are uploaded, exported and deleted on the tab itself.
  installed: [],
  themes: ['edit', 'copy'],
  certificates: ['edit', 'copy'],
  // Layouts are made and copied on their tab, at once; their editor opens
  // at `<id>/edit` (and at `new`, on the starter layout, saved only with
  // Save).
  layouts: ['edit'],
  // Plugins have no form of their own in the path: their settings and log
  // open on the tab.
  plugins: [],
};

/** Tabs without a form for a new entry. */
const tabsWithoutNew: readonly Tab[] = ['installed', 'plugins'];

function tabsOf(page: Page): readonly Tab[] | undefined {
  return (pageTabs as Partial<Record<Page, readonly Tab[]>>)[page];
}

/** Where the app is: a page, and on a list page the form it shows, if
 * any; on a page with tabs in its path also the tab. */
export interface Place {
  page: Page;
  editor: Editor | null;
  tab?: Tab;
}

/** The form named by the parts of a path after its list (`new`,
 * `<id>/<action>`, with `parts` also `<package>/<part>/<action>` for the
 * id of a part of an extension package); `null` for none or one not
 * known. */
function editorFrom(
  rest: string[],
  actions: readonly EditorAction[],
  withNew: boolean,
  parts = false,
) {
  if (rest.length === 1 && rest[0] === 'new' && withNew) return { kind: 'new' } as const;
  const action = rest.at(-1) as EditorAction;
  const ids = rest.slice(0, -1);
  const fits = ids.length === 1 || (parts && ids.length === 2);
  if (fits && ids.every((part) => part !== '') && actions.includes(action)) {
    try {
      return { kind: action, id: ids.map(decodeURIComponent).join('/') };
    } catch {
      // A broken escape: no form.
    }
  }
  return null;
}

/** The path of `editor` below `base`; with `parts`, the id of a part of an
 * extension package (`<package>/<part>`) as two parts of the path. */
function editorPath(base: string, editor: Editor, parts = false): string {
  if (editor.kind === 'new') return `${base}/new`;
  const id = parts
    ? editor.id.split('/').map(encodeURIComponent).join('/')
    : encodeURIComponent(editor.id);
  return `${base}/${id}/${editor.kind}`;
}

/** The forms each list page has besides `new`: `/<page>/new`,
 * `/<page>/<id>/<action>`. The action comes last, as the service answers
 * only paths whose last part has no dot with the app, and ids may have one. */
const editorActions: Partial<Record<Page, readonly EditorAction[]>> = {
  drivers: ['edit'],
  teams: ['edit'],
  cars: ['edit'],
  race_profiles: ['edit', 'copy'],
  track_profiles: ['edit', 'copy'],
  users: ['password'],
  api_tokens: [],
  results: ['view', 'certificates'],
  osrp_devices: ['manage'],
  statistics: ['driver', 'car', 'team'],
  data_import: ['view'],
};

/** List pages without a form for a new entry. */
const withoutNew: readonly Page[] = ['results', 'osrp_devices', 'statistics'];

/** The address of a page of race control, with the form it shows, if
 * any; on a page with tabs in its path, with its tab (the first for a
 * form without one; none: the page's own path, which opens the first). */
export function pageUrl(page: Page, editor: Editor | null = null, tab?: Tab): string {
  const tabs = tabsOf(page);
  if (tabs !== undefined) {
    if (editor === null && tab === undefined) return paths[page];
    const shown = tab !== undefined && tabs.includes(tab) ? tab : tabs[0];
    const base = `${paths[page]}/${shown}`;
    return editor === null ? base : editorPath(base, editor, page === 'extensions');
  }
  if (editor === null || editorActions[page] === undefined) return paths[page];
  if (editor.kind === 'new') return withoutNew.includes(page) ? paths[page] : `${paths[page]}/new`;
  return editorPath(paths[page], editor);
}

/** The place of a page with tabs at `rest`, the parts of the path after
 * the page's own: the tab, then its form; the first tab for a tab not
 * known, the tab's table for a form not known. */
function tabPlace(page: Page, tabs: readonly Tab[], rest: string[]): Place {
  const tab = tabs.find((tab) => tab === rest[0]);
  if (tab === undefined) return { page, editor: null, tab: tabs[0] };
  const withNew = !tabsWithoutNew.includes(tab);
  const parts = page === 'extensions';
  const editor =
    rest.length > 1 ? editorFrom(rest.slice(1), tabActions[tab], withNew, parts) : null;
  return { page, editor, tab };
}

/** The paths the series and the race evenings had when each was a page of
 * its own, up to 0.3.0: links kept elsewhere still open what they name. */
function today(path: string): string {
  const [, page, ...rest] = path.split('/');
  if (page === 'series') return [paths.race_days, 'series', ...rest].join('/');
  if (page !== 'evenings') return path;
  // Its forms were those of the templates, now the plans.
  const tab = rest.at(-1) === 'new' || rest.at(-1) === 'edit' ? 'plans' : 'dates';
  return [paths.race_days, tab, ...rest].join('/');
}

/** The page of race control at `pathname` and the form it shows; a list
 * page with a path it does not know shows its table, a race view whose
 * design is not known the view chooser, anything else the race. */
export function placeFromPath(pathname: string): Place {
  const path = today(pathname.length > 1 ? pathname.replace(/\/+$/, '') : pathname);
  const page = pages.find((page) => paths[page] === path);
  if (page !== undefined) {
    const tabs = tabsOf(page);
    return tabs === undefined ? { page, editor: null } : { page, editor: null, tab: tabs[0] };
  }
  for (const tabbed of Object.keys(pageTabs) as (keyof typeof pageTabs)[]) {
    const prefix = `${paths[tabbed]}/`;
    if (path.startsWith(prefix)) {
      return tabPlace(tabbed, pageTabs[tabbed], path.slice(prefix.length).split('/'));
    }
  }
  // A view the directory does not know opens the chooser.
  if (path.startsWith(`${CHOOSER_URL}/`)) return { page: 'view_chooser', editor: null };
  for (const [listPage, actions] of Object.entries(editorActions) as [
    Page,
    readonly EditorAction[],
  ][]) {
    const prefix = `${paths[listPage]}/`;
    if (!path.startsWith(prefix)) continue;
    const rest = path.slice(prefix.length).split('/');
    return { page: listPage, editor: editorFrom(rest, actions, !withoutNew.includes(listPage)) };
  }
  return { page: 'race', editor: null };
}

/** Whether two forms are the same; `null` is the table. */
export function sameEditor(a: Editor | null, b: Editor | null): boolean {
  if (a === null || b === null) return a === b;
  if (a.kind === 'new' || b.kind === 'new') return a.kind === b.kind;
  return a.kind === b.kind && a.id === b.id;
}

/** The address of a day's page. */
export function dayUrl(id: number, kind: 'view' | 'certificates' = 'view'): string {
  return pageUrl('race_days', { kind, id: String(id) }, 'dates');
}

/** The address of a series' page. */
export function seriesUrl(id: number, kind: 'view' | 'certificates' = 'view'): string {
  return pageUrl('race_days', { kind, id: String(id) }, 'series');
}
