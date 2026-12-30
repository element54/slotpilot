// What `sizecheck.ts` looks at and how it judges it: the screen sizes, the
// pages by the kind of screen they are made for, the checks that run in the
// page, and the report. Plain functions, tested with Vitest
// (`sizecheck-lib.test.ts`) and run by the script under `node`, which strips
// the types. The checks themselves run in the browser (`sizecheck-page.js`),
// with the numbers `pageNumbers` and the function `reach` of this module.

import { builtinViewId, builtinViewNames, type BuiltinViewName } from '../src/lib/views/viewIds.ts';

// ---------------------------------------------------------------------------
// Sizes

export type SizeClass = 'smartphone' | 'large';

/** A window, in CSS pixels. */
export interface Size {
  width: number;
  height: number;
  class: SizeClass;
  /** Used by finger: the pages open with touch, and what is touched must
   * be large enough. */
  touch: boolean;
}

const smartphone = (width: number, height: number): Size => ({
  width,
  height,
  class: 'smartphone',
  touch: true,
});
const large = (width: number, height: number, touch = false): Size => ({
  width,
  height,
  class: 'large',
  touch,
});

/** The common sizes: phones upright and on their side; a tablet upright, a
 * laptop with the browser's bars, and the usual screens up to 4K. */
export const sizes: readonly Size[] = [
  smartphone(360, 800),
  smartphone(390, 844),
  smartphone(844, 390),
  large(800, 1280, true),
  large(1280, 600),
  large(1280, 720),
  large(1920, 1080),
  large(2560, 1440),
  large(3840, 2160),
];

/** A screen on its side, which the timing tower is made for. */
const uprightScreen = large(1080, 1920);

export const sizeName = ({ width, height }: Pick<Size, 'width' | 'height'>) => `${width}x${height}`;

// ---------------------------------------------------------------------------
// Tiers

/** What a page has to do at a class of sizes: work in `full`, be `usable`
 * if need be (everything can be reached and operated), or nothing. */
export type Demand = 'full' | 'usable' | 'none';

export const tierNames = ['A', 'B', 'C', 'D'] as const;
export type Tier = (typeof tierNames)[number];

export const tiers: Record<Tier, { title: string } & Record<SizeClass, Demand>> = {
  A: { title: 'smartphone and large screen', smartphone: 'full', large: 'full' },
  B: { title: 'smartphone, large screen usable', smartphone: 'full', large: 'usable' },
  C: { title: 'large screen, smartphone usable', smartphone: 'usable', large: 'full' },
  D: { title: 'large screen only', smartphone: 'none', large: 'full' },
};

/** The tiers of the argument (`B,A`), in its order; every tier without one.
 * `null` if it names something else. */
export function parseTiers(argument: string | undefined): Tier[] | null {
  if (argument === undefined) return [...tierNames];
  const named = argument.split(',').map((name) => name.trim().toUpperCase());
  if (!named.every((name) => (tierNames as readonly string[]).includes(name))) return null;
  return [...new Set(named)] as Tier[];
}

// ---------------------------------------------------------------------------
// Pages

/** What goes on at the track while a picture is taken, in the order the
 * script goes through them. `unclaimed` is before anything: a new service
 * without a first administrator. `heats_setup` is the setup of a race in heats,
 * `between_heats` the pause after its first; `signup`: the guests' sign-up
 * is open and one waits, in setup. */
export const phases = [
  'unclaimed',
  'setup',
  'lights',
  'running',
  'paused',
  'over',
  'heats_setup',
  'between_heats',
  'signup',
] as const;
export type Phase = (typeof phases)[number];

export interface State {
  /** Names the pictures and the report's lines. */
  name: string;
  /** The address; `{race}` and the like stand for what the script seeded
   * (`seedNames`). */
  path: string;
  /** Who is logged in; missing: nobody. */
  login?: 'race_control' | 'admin';
  /** What goes on meanwhile; missing: setup. */
  during?: Phase;
  /** What is clicked first, one after the other: CSS selectors. */
  click?: string[];
  /** What the browser remembers (`localStorage`). */
  remembers?: Record<string, string>;
  /** The screen was just touched, so a race view shows its menu button. */
  touched?: boolean;
  /** Only at sizes of this class. */
  only?: SizeClass;
  /** A race view that is meant to scroll here, e.g. with more lanes than
   * fit a phone, or the winner screen on it. */
  scrolls?: boolean;
}

export interface PageSpec {
  tier: Tier;
  /** The page's name in `menu.ts`, the short name of a race view with
   * `view-` before it, `layout_editor` or `first_administrator`. */
  page: string;
  /** A race view: a display that is to fit the window without scrolling. */
  view?: BuiltinViewName;
  /** Sizes besides the common ones. */
  extraSizes?: readonly Size[];
  states: State[];
}

/** What the script seeds, by the names the addresses use. */
export const seedNames = [
  'race',
  'heats',
  'driver',
  'car',
  'team',
  'series',
  'evening',
  'planned',
  'template',
  'raceProfile',
  'trackProfile',
  'marshal',
  'signupKey',
] as const;
export type SeedName = (typeof seedNames)[number];
export type Seed = Record<SeedName, string>;

/** `path` with the seeded ids and keys in place. */
export const fillPath = (path: string, seed: Seed): string =>
  path.replace(/\{(\w+)\}/g, (_, name: string) => {
    const value = (seed as Record<string, string | undefined>)[name];
    if (value === undefined) throw new Error(`${path}: nothing seeded is called ${name}.`);
    return encodeURIComponent(value);
  });

const viewPath = (view: BuiltinViewName) => `/view/${builtinViewId(view)}`;

const marshal = 'race_control' as const;
const admin = 'admin' as const;

/** The states of a race a race view shows, by name. */
const racePhases = {
  setup: 'setup',
  'start-lights': 'lights',
  running: 'running',
  paused: 'paused',
  finished: 'over',
} as const satisfies Record<string, Phase>;

/** A list page with its forms: the list, a new entry, one opened. */
const listPage = (path: string, id: string, login: 'race_control' | 'admin'): State[] => [
  { name: 'list', path, login },
  { name: 'new', path: `${path}/new`, login },
  { name: 'edit', path: `${path}/${id}/edit`, login },
];

/** A page as it opens for administrators. */
const adminPage = (page: string, path: string, more: State[] = []): PageSpec => ({
  tier: 'C',
  page,
  states: [{ name: 'page', path, login: admin }, ...more],
});

const tab = (name: string, path: string, id: string, login: 'race_control' | 'admin'): State => ({
  name: `tab-${name.replaceAll('_', '-')}`,
  path,
  login,
  click: [`#${id}-tab-${name}`],
});

/** Every section and group of the side menu open. */
const wholeMenu = JSON.stringify(
  Object.fromEntries(
    [
      'public',
      'views',
      'race_control',
      'admin',
      'evaluation',
      'competitions',
      'track_devices',
      'access',
      'output',
      'system',
    ].map((fold) => [fold, true]),
  ),
);

const arm = '.arm-screen button';
/** The last button of a table's first row that has any: Delete, as a rule. */
const lastRowAction = 'tbody .row-actions > :last-child';
const phone = viewPath('phone');
const chaos = viewPath('chaos');

/** A display's own replay of the club race, paused while racing, and at its
 * end (a replay stops there, however far the link says it stands). */
const replayed = 'replay={race}&replay_at=20000&replay_paused=on';
const replayedToEnd = 'replay={race}&replay_at=3600000&replay_paused=on';

/** The views of tier D: all built in but those of tier B. */
const displayViews = builtinViewNames.filter((view) => view !== 'phone' && view !== 'chaos');

/** Every page and built-in race view, by tier. Race views and layouts out
 * of extension packages are left out: their authors choose the screen. */
export const pageSpecs: readonly PageSpec[] = [
  // --- A: smartphone and large screen
  {
    tier: 'A',
    page: 'race',
    states: [
      ...Object.entries(racePhases).flatMap(([name, during]): State[] => [
        { name: `${name}-race-control`, path: '/', login: marshal, during },
        { name: `${name}-visitor`, path: '/', during },
      ]),
      {
        name: 'running-penalty-form',
        path: '/',
        login: marshal,
        during: 'running',
        click: ['.standings button[aria-label^="Strafe für"]'],
      },
      {
        name: 'running-correction-form',
        path: '/',
        login: marshal,
        during: 'running',
        click: ['.standings button[aria-label^="Korrektur für"]'],
      },
      { name: 'heats-setup-race-control', path: '/', login: marshal, during: 'heats_setup' },
      { name: 'heats-between-race-control', path: '/', login: marshal, during: 'between_heats' },
      {
        name: 'menu-administrator',
        path: '/',
        login: admin,
        only: 'smartphone',
        remembers: { menu: 'open', 'menu-folds': wholeMenu },
      },
      {
        name: 'menu-visitor',
        path: '/',
        only: 'smartphone',
        remembers: { menu: 'open' },
      },
    ],
  },
  {
    tier: 'A',
    page: 'view_chooser',
    states: [
      { name: 'visitor', path: '/view' },
      { name: 'race-control', path: '/view', login: marshal },
    ],
  },
  {
    tier: 'A',
    page: 'results',
    states: [
      { name: 'list', path: '/results', login: marshal },
      { name: 'race', path: '/results/{race}/view', login: marshal },
      { name: 'race-visitor', path: '/results/{race}/view' },
      { name: 'heats', path: '/results/{heats}/view', login: marshal },
      { name: 'certificates', path: '/results/{race}/certificates', login: marshal },
    ],
  },
  {
    tier: 'A',
    page: 'records',
    states: [
      { name: 'page', path: '/records' },
      { name: 'race-control', path: '/records', login: marshal },
    ],
  },
  {
    tier: 'A',
    page: 'statistics',
    states: [
      { name: 'list', path: '/statistics' },
      tab('cars', '/statistics', 'statistics', marshal),
      tab('compare', '/statistics', 'statistics', marshal),
      tab('activity', '/statistics', 'statistics', marshal),
      { name: 'driver', path: '/statistics/{driver}/driver' },
      { name: 'car', path: '/statistics/{car}/car' },
      { name: 'team', path: '/statistics/{team}/team' },
    ],
  },
  {
    tier: 'A',
    page: 'race_days',
    states: [
      { name: 'dates', path: '/race-days/dates' },
      { name: 'day', path: '/race-days/dates/{evening}/view' },
      { name: 'day-certificates', path: '/race-days/dates/{evening}/certificates' },
      { name: 'series', path: '/race-days/series' },
      { name: 'series-view', path: '/race-days/series/{series}/view' },
      { name: 'series-certificates', path: '/race-days/series/{series}/certificates' },
      { name: 'plans', path: '/race-days/plans' },
      // What race control does with it on the way to the race.
      { name: 'manage-dates', path: '/race-days/dates', login: marshal },
      { name: 'attendance', path: '/race-days/dates/{planned}/start', login: marshal },
    ],
  },
  { tier: 'A', page: 'log', states: [{ name: 'race', path: '/log?result={race}' }] },
  {
    tier: 'A',
    page: 'drivers',
    states: [
      ...listPage('/drivers', '{driver}', marshal),
      { name: 'delete-question', path: '/drivers', login: marshal, click: [lastRowAction] },
    ],
  },
  { tier: 'A', page: 'teams', states: listPage('/teams', '{team}', marshal) },
  { tier: 'A', page: 'cars', states: listPage('/cars', '{car}', marshal) },
  {
    tier: 'A',
    page: 'signups',
    states: [
      { name: 'closed', path: '/signups', login: marshal },
      { name: 'open', path: '/signups', login: marshal, during: 'signup' },
      { name: 'guest-closed', path: '/signup?key=old' },
      { name: 'guest-form', path: '/signup?key={signupKey}', during: 'signup' },
      {
        name: 'guest-form-new-car',
        path: '/signup?key={signupKey}',
        during: 'signup',
        click: ['input[type="radio"][value="new"]'],
      },
    ],
  },
  {
    tier: 'A',
    page: 'first_administrator',
    states: [{ name: 'page', path: '/', during: 'unclaimed' }],
  },
  { tier: 'A', page: 'login', states: [{ name: 'page', path: '/login' }] },
  { tier: 'A', page: 'account', states: [{ name: 'page', path: '/account', login: marshal }] },
  {
    tier: 'A',
    page: 'about',
    states: [
      { name: 'page', path: '/about' },
      { name: 'tab-licenses', path: '/about', click: ['#about-tab-licenses'] },
    ],
  },

  // --- B: smartphone, usable on a large screen
  {
    tier: 'B',
    page: 'view-phone',
    view: 'phone',
    states: [
      { name: 'choose-lanes', path: phone },
      { name: 'no-lane-of-the-track', path: `${phone}?lanes=9` },
      ...Object.entries(racePhases).flatMap(([name, during]): State[] => {
        // The winner screen on a phone: its list scrolls above the buttons.
        const shown = { path: `${phone}?lanes=1`, during, scrolls: during === 'over' };
        return [
          { name: `${name}-lane-1`, ...shown },
          { name: `${name}-lane-1-race-control`, ...shown, login: marshal },
        ];
      }),
      {
        name: 'running-lane-1-chosen',
        path: phone,
        during: 'running',
        remembers: { 'phone.lanes': '1' },
      },
      { name: 'running-lanes-1-2', path: `${phone}?lanes=1,2`, during: 'running', scrolls: true },
      {
        name: 'running-all-lanes',
        path: phone,
        during: 'running',
        remembers: { 'phone.lanes': 'all' },
        scrolls: true,
      },
      { name: 'running-touched', path: `${phone}?lanes=1`, during: 'running', touched: true },
      {
        name: 'finished-all-lanes',
        path: `${phone}?lanes=1,2,3,4,5,6`,
        during: 'over',
        scrolls: true,
      },
      { name: 'replay-lane-1', path: `${phone}?lanes=1&${replayed}` },
      { name: 'between-heats-lane-1', path: `${phone}?lanes=1`, during: 'between_heats' },
    ],
  },
  {
    tier: 'B',
    page: 'view-chaos',
    view: 'chaos',
    states: [
      { name: 'to-arm', path: chaos },
      { name: 'to-arm-race-control', path: chaos, login: marshal },
      ...Object.entries(racePhases).flatMap(([name, during]): State[] => [
        { name, path: chaos, during, click: [arm] },
        { name: `${name}-race-control`, path: chaos, login: marshal, during, click: [arm] },
      ]),
      { name: 'running-touched', path: chaos, during: 'running', click: [arm], touched: true },
      { name: 'between-heats', path: chaos, during: 'between_heats', click: [arm] },
      {
        name: 'between-heats-race-control',
        path: chaos,
        login: marshal,
        during: 'between_heats',
        click: [arm],
      },
    ],
  },

  // --- C: large screen, usable on a smartphone
  {
    tier: 'C',
    page: 'analysis',
    states: [{ name: 'race', path: '/analysis?result={race}' }],
  },
  {
    tier: 'C',
    page: 'race_days',
    states: [
      { name: 'manage-day', path: '/race-days/dates/{evening}/view', login: marshal },
      { name: 'new-day', path: '/race-days/dates/new', login: marshal },
      { name: 'unplanned-day', path: '/race-days/dates/new/start', login: marshal },
      { name: 'edit-day', path: '/race-days/dates/{planned}/edit', login: marshal },
      { name: 'manage-series', path: '/race-days/series', login: marshal },
      { name: 'manage-series-view', path: '/race-days/series/{series}/view', login: marshal },
      { name: 'new-series', path: '/race-days/series/new', login: marshal },
      { name: 'edit-series', path: '/race-days/series/{series}/edit', login: marshal },
      { name: 'import-series', path: '/race-days/series/{series}/import', login: marshal },
      { name: 'manage-plans', path: '/race-days/plans', login: marshal },
      { name: 'new-plan', path: '/race-days/plans/new', login: marshal },
      { name: 'edit-plan', path: '/race-days/plans/{template}/edit', login: marshal },
    ],
  },
  {
    tier: 'C',
    page: 'race_profiles',
    states: [
      ...listPage('/race-profiles', '{raceProfile}', marshal),
      ...['race', 'practice', 'meeting', 'fuel', 'rain', 'lights', 'penalties', 'changes'].map(
        (name) => tab(name, '/race-profiles/{raceProfile}/edit', 'race', marshal),
      ),
    ],
  },
  {
    tier: 'C',
    page: 'slideshow',
    states: [{ name: 'page', path: '/slideshow', login: marshal }],
  },
  {
    tier: 'C',
    page: 'lap_log',
    states: [
      { name: 'laps', path: '/lap-log', login: marshal },
      tab('passes', '/lap-log', 'lap-log', marshal),
    ],
  },
  {
    tier: 'C',
    page: 'command_log',
    states: [{ name: 'page', path: '/command-log', login: marshal }],
  },
  {
    tier: 'C',
    page: 'track_profiles',
    states: [
      ...listPage('/track-profiles', '{trackProfile}', admin),
      ...['devices', 'lanes'].map((name) =>
        tab(name, '/track-profiles/{trackProfile}/edit', 'track', admin),
      ),
    ],
  },
  adminPage('osrp_devices', '/osrp-devices'),
  adminPage('users', '/users', [
    { name: 'new', path: '/users/new', login: admin },
    { name: 'password', path: '/users/{marshal}/password', login: admin },
  ]),
  adminPage('api_tokens', '/api-tokens', [{ name: 'new', path: '/api-tokens/new', login: admin }]),
  adminPage('extensions', '/extensions/installed', [
    { name: 'themes', path: '/extensions/themes', login: admin },
    { name: 'themes-preview', path: '/extensions/themes', login: admin, click: [lastRowAction] },
    { name: 'themes-new', path: '/extensions/themes/new', login: admin },
    { name: 'certificates', path: '/extensions/certificates', login: admin },
    { name: 'certificates-new', path: '/extensions/certificates/new', login: admin },
    { name: 'layouts', path: '/extensions/layouts', login: admin },
    { name: 'plugins', path: '/extensions/plugins', login: admin },
  ]),
  adminPage('track_test', '/track-test'),
  adminPage('connector_test', '/connector-test'),
  adminPage('backup', '/backup', [
    tab('download', '/backup', 'backup', admin),
    tab('restore', '/backup', 'backup', admin),
  ]),
  adminPage('data_import', '/data-import', [
    { name: 'new', path: '/data-import/new', login: admin },
  ]),
  adminPage('service', '/service', [
    { name: 'stop-question', path: '/service', login: admin, click: ['.buttons button.danger'] },
  ]),
  adminPage('login_settings', '/login-settings'),
  adminPage('browser_settings', '/browser-settings'),
  adminPage('network_settings', '/network-settings'),
  adminPage(
    'speech_settings',
    '/speech-settings',
    ['events', 'pronunciation', 'install', 'test'].map((name) =>
      tab(name, '/speech-settings', 'speech', admin),
    ),
  ),
  adminPage('result_settings', '/result-settings'),

  // --- D: large screen only
  ...displayViews.map((view): PageSpec => ({
    tier: 'D',
    page: `view-${view}`,
    view,
    ...(view === 'tower' ? { extraSizes: [uprightScreen] } : {}),
    states: [
      ...Object.entries(racePhases).map(([name, during]): State => ({
        name,
        path: viewPath(view),
        during,
      })),
      {
        name: 'finished-without-winner-screen',
        path: `${viewPath(view)}?winner=off`,
        during: 'over',
      },
      // With race control's commands over the view.
      { name: 'setup-race-control', path: viewPath(view), login: marshal },
      { name: 'paused-race-control', path: viewPath(view), login: marshal, during: 'paused' },
      {
        name: 'finished-race-control-without-winner-screen',
        path: `${viewPath(view)}?winner=off`,
        login: marshal,
        during: 'over',
      },
      { name: 'between-heats', path: viewPath(view), during: 'between_heats' },
      // The bracket shows no single run, so no replay on its display alone.
      ...(view === 'bracket'
        ? []
        : [
            { name: 'replay', path: `${viewPath(view)}?${replayed}` },
            { name: 'replay-finished', path: `${viewPath(view)}?${replayedToEnd}` },
          ]),
    ],
  })),
  {
    tier: 'D',
    page: 'layout_editor',
    states: [{ name: 'new', path: '/extensions/layouts/new', login: admin }],
  },
];

// ---------------------------------------------------------------------------
// Shots

export interface Shot {
  tier: Tier;
  page: string;
  state: State;
  /** Where the state stands among the page's. */
  index: number;
  size: Size;
  demand: 'full' | 'usable';
  /** The names of the pictures without their ending. */
  file: string;
  view: boolean;
}

/** The name of a picture: sorts by tier, page, state and size. */
const fileName = (tier: Tier, page: string, index: number, state: string, size: Size) => {
  const two = String(index + 1).padStart(2, '0');
  const width = String(size.width).padStart(4, '0');
  const height = String(size.height).padStart(4, '0');
  return `${tier}_${page.replaceAll('_', '-')}_${two}-${state}_${width}x${height}`;
};

/** The pictures of `chosen` tiers, in the order of the pages. */
export function shotsOf(chosen: readonly Tier[]): Shot[] {
  return chosen.flatMap((tier) =>
    pageSpecs
      .filter((spec) => spec.tier === tier)
      .flatMap((spec) =>
        spec.states.flatMap((state, index) =>
          [...sizes, ...(spec.extraSizes ?? [])].flatMap((size): Shot[] => {
            const demand = tiers[tier][size.class];
            if (demand === 'none') return [];
            if (state.only !== undefined && state.only !== size.class) return [];
            return [
              {
                tier,
                page: spec.page,
                state,
                index,
                size,
                demand,
                file: fileName(tier, spec.page, index, state.name, size),
                view: spec.view !== undefined,
              },
            ];
          }),
        ),
      ),
  );
}

// ---------------------------------------------------------------------------
// Findings

export const checkNames = [
  'sideways',
  'poking',
  'unreachable',
  'clipped',
  'hidden',
  'covered',
  'overlaid',
  'crowding',
  'touch',
  'scrolling',
] as const;
export type Check = (typeof checkNames)[number];

export const checkTitles: Record<Check, string> = {
  sideways: 'The page scrolls sideways',
  poking: 'Sticks out of the panel it is in',
  unreachable: 'Outside the window, out of reach',
  clipped: 'Cut off without an ellipsis',
  hidden: 'A control out of sight in something that scrolls sideways',
  covered: 'Covered by something else',
  overlaid: 'Text of the race view under something that stays in place',
  crowding: 'Leaves little of the window while the page scrolls',
  touch: 'Small for a finger',
  scrolling: 'The race view scrolls',
};

export const severities = ['error', 'warning', 'hint'] as const;
export type Severity = (typeof severities)[number];

/** What a check found in a page, at one element or several alike. */
export interface RawFinding {
  check: Check;
  /** The element, by its tags and classes: the same for elements alike. */
  selector: string;
  /** Its text, or of the first of several. */
  text: string;
  /** How many elements alike. */
  count: number;
  /** The worst number measured: the pixels too many, or the smaller side of
   * a touch target. */
  value: number;
  /** All that was measured, in words. */
  detail: string;
  /** Covered only at an edge, not in its middle. */
  partly?: boolean;
}

/** Below this many pixels a touch target is an error … */
export const TOUCH_MIN = 24;
/** … and below this one a hint. */
export const TOUCH_GOOD = 44;

/** The numbers the checks in the page go by. */
export const pageNumbers = {
  touchGood: TOUCH_GOOD,
  /** Pixels by which something may stick out: fractions, borders. */
  tolerance: 2,
};

/** A box in the window, in CSS pixels. */
export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** What an element around another does with what sticks out of it. */
export type Overflow = 'visible' | 'hidden' | 'scroll';

/** An element around another that does not show all that sticks out. */
export interface Clip extends Box {
  x: Overflow;
  y: Overflow;
}

/** Whether a text of a race view tells something: a value, a name or a
 * label, not only a dash or a sign in place of a value there is none of.
 * What stays in place may cover that as it may an empty area. Runs in the
 * page, so it uses nothing of this module. */
export function tells(text: string): boolean {
  return /[\p{L}\p{N}]/u.test(text);
}

/** Whether an element, by its box and style, is text for screen readers
 * only: shrunk to a pixel with the rest cut off. Never the page's body
 * (`page`), which has no height of its own under a screen that stands fixed
 * over it, such as the winner screen. Runs in the page, so it uses nothing
 * of this module. */
export function tucked(el: {
  page: boolean;
  width: number;
  height: number;
  overflow: string;
  display: string;
  clipPath: string;
}): boolean {
  if (el.page) return false;
  const tiny = el.width <= 1 || el.height <= 1;
  return (
    (tiny && el.overflow !== 'visible' && el.display !== 'inline') || el.clipPath === 'inset(50%)'
  );
}

/** The share of the window's height, in percent, that something takes which
 * stays in place while the page scrolls; `null` where that leaves enough, it
 * takes up to half of the width, or the page does not scroll at all. Runs in
 * the page, so it uses nothing of this module. */
export function crowds(
  box: { width: number; height: number },
  window: { width: number; height: number },
  pageHeight: number,
): number | null {
  if (pageHeight <= window.height + 1 || box.width <= window.width / 2) return null;
  const share = Math.round((100 * box.height) / window.height);
  return share > 35 ? share : null;
}

/** How much of `box` can never be seen, in pixels: `cutX` and `cutY` cut
 * off by an element around it that hides what sticks out (`clips`, from the
 * inside out), `outX` and `outY` outside the window. What an element around
 * it scrolls to counts as seen, and so does what `page` scrolls to. Runs in
 * the page too, so it uses nothing but the language. */
export function reach(
  box: Box,
  clips: readonly Clip[],
  page: { width: number; height: number; x: Overflow; y: Overflow },
): { cutX: number; cutY: number; outX: number; outY: number } {
  let { left, top, right, bottom } = box;
  let cutX = 0;
  let cutY = 0;
  const within = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);
  for (const clip of clips) {
    if (clip.x !== 'visible') {
      if (clip.x === 'hidden') cutX = Math.max(cutX, clip.left - left, right - clip.right);
      left = within(left, clip.left, clip.right);
      right = within(right, clip.left, clip.right);
    }
    if (clip.y !== 'visible') {
      if (clip.y === 'hidden') cutY = Math.max(cutY, clip.top - top, bottom - clip.bottom);
      top = within(top, clip.top, clip.bottom);
      bottom = within(bottom, clip.top, clip.bottom);
    }
  }
  const outX = Math.max(0, -left, page.x === 'hidden' ? right - page.width : 0);
  const outY = Math.max(0, -top, page.y === 'hidden' ? bottom - page.height : 0);
  return { cutX, cutY, outX, outY };
}

/** How bad a finding is where the page has to work in full. */
function fullSeverity(finding: RawFinding, scrolls: boolean): Severity {
  switch (finding.check) {
    case 'sideways':
    case 'unreachable':
    case 'hidden':
      return 'error';
    case 'poking':
    case 'clipped':
    case 'overlaid':
    case 'crowding':
      return 'warning';
    case 'covered':
      return finding.partly ? 'hint' : 'error';
    case 'touch':
      return finding.value < TOUCH_MIN ? 'error' : 'hint';
    case 'scrolling':
      return scrolls ? 'hint' : 'error';
  }
}

/** How bad `finding` is: a step less where the page only has to be usable. */
export function severityOf(
  finding: RawFinding,
  { demand, scrolls = false }: { demand: 'full' | 'usable'; scrolls?: boolean },
): Severity {
  const full = fullSeverity(finding, scrolls);
  if (demand === 'full') return full;
  return full === 'error' ? 'warning' : 'hint';
}

export interface Seen {
  state: string;
  size: string;
  count: number;
  value: number;
  detail: string;
  picture: string;
}

/** The same finding, as bad, wherever it was seen. */
export interface Finding {
  tier: Tier;
  page: string;
  check: Check;
  severity: Severity;
  selector: string;
  text: string;
  seen: Seen[];
}

export interface Measured {
  shot: Shot;
  picture: string;
  findings: RawFinding[];
}

/** A picture that could not be taken, and why. */
export interface Failed {
  file: string;
  why: string;
}

const rank = (severity: Severity) => severities.indexOf(severity);

/** The findings of all pictures, the same one at several states and sizes
 * as one: by tier (in the order given), page, severity and check. */
export function mergeFindings(measured: readonly Measured[]): Finding[] {
  const merged = new Map<string, Finding>();
  for (const { shot, picture, findings } of measured) {
    for (const raw of findings) {
      const severity = severityOf(raw, { demand: shot.demand, scrolls: shot.state.scrolls });
      const key = [shot.tier, shot.page, raw.check, severity, raw.selector].join('\n');
      let finding = merged.get(key);
      if (finding === undefined) {
        finding = {
          tier: shot.tier,
          page: shot.page,
          check: raw.check,
          severity,
          selector: raw.selector,
          text: raw.text,
          seen: [],
        };
        merged.set(key, finding);
      }
      finding.seen.push({
        state: shot.state.name,
        size: sizeName(shot.size),
        count: raw.count,
        value: raw.value,
        detail: raw.detail,
        picture,
      });
    }
  }
  const pages = [...new Set(measured.map(({ shot }) => `${shot.tier}\n${shot.page}`))];
  const place = (finding: Finding) => pages.indexOf(`${finding.tier}\n${finding.page}`);
  return [...merged.values()].sort(
    (a, b) =>
      place(a) - place(b) ||
      rank(a.severity) - rank(b.severity) ||
      checkNames.indexOf(a.check) - checkNames.indexOf(b.check) ||
      a.selector.localeCompare(b.selector),
  );
}

/** Where a finding was seen, states with the same sizes together, with the
 * most that was measured at each size in brackets (the least of a touch
 * target): `list, new: 360x800 (12), 390x844 (3); edit: 360x800 (12)`. */
export function seenAt(
  seen: readonly Pick<Seen, 'state' | 'size' | 'value'>[],
  smaller = false,
): string {
  const of = (key: 'state' | 'size', value: string) => seen.filter((each) => each[key] === value);
  const statesOf = new Map<string, string[]>();
  for (const state of new Set(seen.map((each) => each.state))) {
    const sizes = of('state', state)
      .map((each) => each.size)
      .join(', ');
    statesOf.set(sizes, [...(statesOf.get(sizes) ?? []), state]);
  }
  return [...statesOf]
    .map(([sizes, states]) => {
      const at = sizes.split(', ').map((size) => {
        const values = of('size', size)
          .filter((each) => states.includes(each.state))
          .map((each) => each.value);
        const most = smaller ? Math.min(...values) : Math.max(...values);
        return `${size} (${Math.round(most)})`;
      });
      return `${states.join(', ')}: ${at.join(', ')}`;
    })
    .join('; ');
}

/** The worst of where a finding was seen: the most pixels too many, or the
 * smallest touch target. */
export function worst(finding: Finding): Seen {
  const smaller = finding.check === 'touch';
  return finding.seen.reduce((a, b) => ((smaller ? b.value < a.value : b.value > a.value) ? b : a));
}

// ---------------------------------------------------------------------------
// The report

const escaped = (text: string) => text.replaceAll('|', '\\|').replaceAll('`', "'");

/** The report to read: the counts, then each tier's pages with their
 * findings, one line each. */
export function reportText(
  chosen: readonly Tier[],
  measured: readonly Measured[],
  findings: readonly Finding[],
  failed: readonly Failed[] = [],
): string {
  const lines = ['# The pages at common screen sizes', ''];
  const pages = new Set(measured.map(({ shot }) => `${shot.tier} ${shot.page}`));
  const states = new Set(measured.map(({ shot }) => `${shot.tier} ${shot.page} ${shot.index}`));
  const at = new Set(measured.map(({ shot }) => sizeName(shot.size)));
  lines.push(
    `${pages.size} pages in ${states.size} states at ${at.size} sizes: ${measured.length} ` +
      'combinations, each with a picture of the window and, where the page scrolls, one of the ' +
      'whole page (`…_full.png`).',
    '',
    'An error keeps something from being read or used; a warning is worth a look; a hint is a ' +
      `touch target below ${TOUCH_GOOD} pixels or something partly covered. Where a page only ` +
      'has to be usable, each counts a step less. The checks are automatic: look at the picture ' +
      'before changing anything. In brackets behind a size: the pixels too many, the share ' +
      'covered in percent, or the smaller side of a touch target.',
    '',
    '| Tier | Made for | Errors | Warnings | Hints |',
    '| --- | --- | --- | --- | --- |',
  );
  for (const tier of chosen) {
    const count = (severity: Severity) =>
      findings.filter((each) => each.tier === tier && each.severity === severity).length;
    lines.push(
      `| ${tier} | ${tiers[tier].title} | ${severities.map((each) => count(each)).join(' | ')} |`,
    );
  }
  if (failed.length > 0) {
    lines.push('', '## Not taken', '');
    for (const { file, why } of failed) lines.push(`- ${file}: ${escaped(why)}`);
  }
  for (const tier of chosen) {
    lines.push('', `## Tier ${tier}: ${tiers[tier].title}`);
    const inTier = measured.filter(({ shot }) => shot.tier === tier);
    for (const page of new Set(inTier.map(({ shot }) => shot.page))) {
      lines.push('', `### ${page}`, '');
      const found = findings.filter((each) => each.tier === tier && each.page === page);
      if (found.length === 0) lines.push('Nothing found.');
      for (const finding of found) {
        const most = worst(finding);
        const many = most.count > 1 ? `, ${most.count} alike` : '';
        const text = finding.text === '' ? '' : ` “${escaped(finding.text)}”`;
        lines.push(
          `- **${finding.severity}** ${checkTitles[finding.check]}: ` +
            `\`${escaped(finding.selector)}\`${text}${many}: ${escaped(most.detail)}. ` +
            `Seen in ${seenAt(finding.seen, finding.check === 'touch')}. [${most.picture}](${most.picture})`,
        );
      }
    }
  }
  return `${lines.join('\n')}\n`;
}
