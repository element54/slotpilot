// Which page a link opens. A race view is its id as a path and plain
// URL parameters, e.g.
// `/view/slotpilot-tv?lanes=1,3&mode=dark&theme=club&lang=de&sound=on`,
// last the view's own settings, if it has any, as `o.<key>=<value>`;
// `/view` alone is the page that builds such links. A preset saved in the
// service holds the same settings as a JSON object and opens with
// `/preset/<slug>`. Links and presets saved before the built-in views'
// ids had `slotpilot-` name them by their older names (`/view/tv`), which
// are still read and never written. A link or preset may name the layout
// of a package, which the page knows only once it has loaded the views of
// packages: until then its settings are pending (`ViewSettings.pending`),
// with the id and the view's own settings kept as they came, and
// `resolvePending` decides once the directory has them.
// `/design-sample` is the sample page of the interface that previews show.
// Everything else is race control.

import { languages, type Language } from '../i18n';
import { MAX_LANES } from '../profiles';
import type { ColorScheme } from '../theme';
import { isPartId, isReservedId, isValidId } from '../appearance/validate';
import { defaultSay, formatSay, parseSay, sayFrom, type SayKind } from './say';
import { defaultTones, formatTones, parseTones, tonesFrom, type ToneKind } from './signals';
import { defaultSpeed, speedFrom, type SpeedMode } from './speed';
import { replayLink, replayLinkQuery, type ReplayPosition } from '../replay';
import { ghostFrom, type GhostMode } from './ghost';
import { defaultView, resolveViewId, viewEntry, type ViewId } from './directory';
import { LAYOUT_DRAFT_VIEW } from './viewIds';
import {
  linkOptions,
  optionsQuery,
  presetOptions,
  rawOptionsQuery,
  writtenOptions,
} from './options';

/** Whether a view shows lanes, and so has lanes, speeds, sound, the start
 * lights and the winner screen to choose; the chaos button shows only the
 * race's state, the bracket only the bracket. */
export function showsLanes(view: ViewId): boolean {
  return viewEntry(view)?.lanes ?? false;
}

/** Whether a display shows the logo anywhere, in the view itself (`logo`
 * in the directory) or on its winner screen, so it can be switched off.
 * The winner screen shows it over every view it covers. */
export function showsLogo(view: ViewId, winner: boolean): boolean {
  const entry = viewEntry(view);
  return entry !== null && (entry.logo || (winner && entry.covered));
}

/** Whether a display can do without race control's buttons on a view: where
 * the frame lays them over it or below the bracket. The chaos button and a
 * block of a layout have them as their content. */
export function controlsHideable(view: ViewId): boolean {
  const controls = viewEntry(view)?.controls;
  return controls === 'overlay' || controls === 'phone' || controls === 'footer';
}

/** The most lanes a track can have. */
export { MAX_LANES };

export interface ViewSettings {
  /** The view shown, by its id (`directory.ts`). */
  design: ViewId;
  /** Lane indices counted from 0, ascending; `null`: all lanes of the track. */
  lanes: number[] | null;
  /** The colour scheme; `null`: the one saved in the browser, else the
   * system's. */
  mode: ColorScheme | null;
  /** The id of the display's own theme (`standard` for the standard);
   * `null`: the installation's display theme. One that is missing or has a
   * problem shows the installation's too. */
  theme: string | null;
  /** `null`: the language saved in the browser, else the browser's. */
  language: Language | null;
  /** Whether the display speaks; it asks for a click first. */
  sound: boolean;
  /** The race events announced, and whether the start lights beep. */
  say: SayKind[];
  /** The race events that play a signal tone. */
  tones: ToneKind[];
  /** How speeds are shown, on lanes whose length the track profile gives. */
  speed: SpeedMode;
  /** Whether the winner screen covers the design once a race or a
   * qualifying is over, and the finish screen of a heat between heats. */
  winner: boolean;
  /** Whether the start lights show over the design; their tones follow
   * `tones` alone. */
  startLights: boolean;
  /** Whether race control's buttons show, with its login; without them the
   * display only shows, and takes no keys of race control either (on designs
   * where they can be hidden, `controlsHideable`). */
  controls: boolean;
  /** Whether the one logo shows (the track's, else the theme's, else
   * SlotPilot's; lib/views/logo.ts), in designs with one; stored as
   * `track_logo`, its name from when it was the track's logo alone. */
  logo: boolean;
  /** Whether the winner's own melody (the driver's or team's) plays
   * instead of the fanfare, if there is one. */
  ownSounds: boolean;
  /** Whether the slide show covers the design while race control is in
   * setup and nothing is under way (on designs that have it). */
  slideshow: boolean;
  /** Whether rain falls over the design while it rains (on designs that
   * have it, `hasRainEffect`). */
  rain: boolean;
  /** What the ghost drives against in practice and qualifying, or off (on
   * designs that have it, `hasGhost`). */
  ghost: GhostMode;
  /** The view's own settings as the link or preset gives them (`o.<key>`,
   * `options`), unchecked; kept when another view is shown, written only
   * as far as the view shown describes them (lib/views/options.ts), or
   * all as they came while pending. */
  options: Record<string, string>;
  /** Whether `design` names a view the directory did not know when the
   * link or preset was read, but a package may have: the id of a package
   * (`isPackageViewId`). Until the page has the views of packages it
   * shows none, and writes the id and `options` back as they came;
   * `resolvePending` decides then. */
  pending: boolean;
}

/** View settings while they are being chosen: the design may be missing. */
export type ViewDraft = Omit<ViewSettings, 'design'> & { design: ViewId | null };

export type Route =
  | { page: 'control' }
  /** `replay`: the saved result the display replays for itself, if its
   * link says so (`replay=<id>`); `preview`: shown as a preview in a
   * frame (`preview=1`), which acts on nothing (lib/views/preview.ts). */
  | { page: 'view'; settings: ViewSettings; replay?: number; preview?: true }
  | { page: 'chooser'; settings: ViewDraft }
  | { page: 'preset'; slug: string }
  /** The guests' sign-up page, with the key of its link (`null` without). */
  | { page: 'signup'; key: string | null }
  /** The sample page of the interface, in the colour scheme of its link
   * (`mode`; `null`: the browser's). */
  | { page: 'design-sample'; mode: ColorScheme | null };

/** Lanes counted from 1, separated by commas, as lane indices counted from
 * 0; `null` (all lanes) if none is valid. */
export function parseLanes(text: string | null): number[] | null {
  const lanes = new Set<number>();
  for (const part of (text ?? '').split(',')) {
    const trimmed = part.trim();
    if (!/^\d+$/.test(trimmed)) continue;
    const number = Number(trimmed);
    if (number >= 1 && number <= MAX_LANES) lanes.add(number - 1);
  }
  return lanes.size === 0 ? null : [...lanes].sort((a, b) => a - b);
}

/** Lane indices as written in a link: counted from 1. */
export function formatLanes(lanes: number[]): string {
  return [...lanes]
    .sort((a, b) => a - b)
    .map((lane) => lane + 1)
    .join(',');
}

/** The view a link or preset names by its id or an older name, `null` if
 * the directory has none of that name. */
const designOf = (value: string | null): ViewId | null => resolveViewId(value);

/** Whether `value` may be the id of a view of a package, which the
 * directory knows only once the page has loaded them: the id of a part
 * (`<package>/<part>`, `isPartId`) whose package's id is not reserved for
 * what is built in, alone (a layout, a plugin's view without a name) or
 * with the name of a plugin's view after a dot (`lap-board/board.split`),
 * of the form of a package's id. */
export function isPackageViewId(value: string | null): value is string {
  if (value === null) return false;
  const dot = value.indexOf('.');
  const id = dot < 0 ? value : value.slice(0, dot);
  const name = dot < 0 ? null : value.slice(dot + 1);
  return isPartId(id) && !isReservedId(id.split('/')[0]!) && (name === null || isValidId(name));
}
const isLanguage = (value: string | null): value is Language =>
  (languages as readonly (string | null)[]).includes(value);
const isScheme = (value: string | null): value is ColorScheme =>
  value === 'light' || value === 'dark';
/** A theme's id as a link or preset gives it: one built in (of the form
 * of a package's id) or one of a package (`<package>/<part>`), else none. */
const themeId = (value: string | null): string | null =>
  value !== null && (isValidId(value) || isPartId(value)) ? value : null;

/** The parts of `pathname` without empty ones (`/view/slotpilot-tv/` →
 * `view`, `slotpilot-tv`). */
const pathParts = (pathname: string) => pathname.split('/').filter((part) => part !== '');

/** The view a path names after `/view/`: one part for a view built in
 * (`slotpilot-tv`), two for a view of a package (`club/tv`,
 * `lap-board/board.split`); `undefined` for none, `null` for more. */
function viewOfPath(rest: string[]): string | null | undefined {
  if (rest.length === 0) return undefined;
  if (rest.length === 1) return rest[0];
  if (rest.length === 2) return `${rest[0]}/${rest[1]}`;
  return null;
}

/** The view settings of a link but the design, from its parameters. */
function linkSettings(params: URLSearchParams): Omit<ViewSettings, 'design'> {
  const mode = params.get('mode');
  const language = params.get('lang');
  return {
    lanes: parseLanes(params.get('lanes')),
    mode: isScheme(mode) ? mode : null,
    // An old link's `theme=dark` names a theme "dark": there is none, and
    // the display shows the installation's in the browser's colour scheme.
    theme: themeId(params.get('theme')),
    language: isLanguage(language) ? language : null,
    sound: params.get('sound') === 'on',
    say: parseSay(params.get('say')),
    tones: parseTones(params.get('tones')),
    speed: speedFrom(params.get('speed')),
    winner: params.get('winner') !== 'off',
    startLights: params.get('start_lights') !== 'off',
    controls: params.get('controls') !== 'off',
    logo: params.get('track_logo') !== 'off',
    ownSounds: params.get('own_sounds') !== 'off',
    slideshow: params.get('slideshow') !== 'off',
    rain: params.get('rain') !== 'off',
    ghost: ghostFrom(params.get('ghost')),
    options: linkOptions(params),
    pending: false,
  };
}

/** The page that a link with path `pathname` and query string `search`
 * opens. */
export function parseRoute(pathname: string, search: string): Route {
  const [first, second, ...more] = pathParts(pathname);
  if (first === 'preset' && second !== undefined && more.length === 0) {
    let slug: string;
    try {
      slug = decodeURIComponent(second);
    } catch {
      return { page: 'control' };
    }
    return { page: 'preset', slug };
  }
  if (first === 'signup' && second === undefined) {
    return { page: 'signup', key: new URLSearchParams(search).get('key') };
  }
  if (first === 'design-sample' && second === undefined) {
    const mode = new URLSearchParams(search).get('mode');
    return { page: 'design-sample', mode: isScheme(mode) ? mode : null };
  }
  if (first !== 'view') return { page: 'control' };
  const named = viewOfPath(second === undefined ? [] : [second, ...more]);
  if (named === null) return { page: 'control' };
  const params = new URLSearchParams(search);
  const preview = params.get('preview') === '1';
  // The layout editor's draft is a view only in its preview's frame.
  const known = preview && named === LAYOUT_DRAFT_VIEW ? named : designOf(named ?? null);
  const rest = linkSettings(params);
  // An id no view has yet may be a package's, to be known once the page
  // has their views; any other the chooser takes.
  const pending = known === null && isPackageViewId(named ?? null);
  const design = known ?? (pending ? named! : null);
  if (design === null) return { page: 'chooser', settings: { design: null, ...rest } };
  const replay = replayLink(params);
  return {
    page: 'view',
    settings: { ...rest, design, pending },
    ...(replay === null ? {} : { replay }),
    ...(preview ? { preview: true as const } : {}),
  };
}

/** The view settings the chooser starts from, as the query string `search`
 * of its link gives them; it has no design. */
export function chooserDraft(search: string): ViewDraft {
  return { design: null, ...linkSettings(new URLSearchParams(search)) };
}

/** The lane choice with `lane` switched on or off, on a track with
 * `laneCount` lanes; `null` once all its lanes are chosen. */
export function toggleLane(
  lanes: number[] | null,
  lane: number,
  laneCount: number,
): number[] | null {
  const all = Array.from({ length: laneCount }, (_, index) => index);
  const chosen = new Set(lanes ?? all);
  if (chosen.has(lane)) chosen.delete(lane);
  else chosen.add(lane);
  if (all.every((index) => chosen.has(index))) return null;
  return [...chosen].sort((a, b) => a - b);
}

/** The address of the page that builds links to views. */
export const CHOOSER_URL = '/view';

/** The path of view `view`, below the chooser: `/view/<id>`. Every link,
 * replay, preview and menu entry of a view starts with it. */
export function viewPath(view: ViewId): string {
  return `${CHOOSER_URL}/${view}`;
}

/** The address a view opened at `pathname` with query string `search`
 * puts into the address bar instead: for a link by an older name of the
 * view, or with a slash at the end, the path by its id (`/view/tv/` →
 * `/view/slotpilot-tv`) with the query as it is, letter by letter; `null`
 * for every other address, which stays as it is. So bookmarks and copies
 * of the address name views by their ids. */
export function canonicalViewAddress(pathname: string, search: string): string | null {
  const [first, ...more] = pathParts(pathname);
  const named = viewOfPath(more);
  if (first !== 'view' || named === undefined || named === null) return null;
  const id = resolveViewId(named);
  if (id === null || pathname === viewPath(id)) return null;
  return `${viewPath(id)}${search}`;
}

/** The description of the own settings of view `view`; none for one the
 * directory does not know. */
const ownSettings = (view: ViewId) => viewEntry(view)?.settings ?? [];

/** The address of the link that opens a view; with `replay`, one that
 * replays that saved result for itself, from `position` if given. */
export function viewUrl(
  settings: ViewSettings,
  replay: number | null = null,
  position: ReplayPosition | null = null,
): string {
  const parts: string[] = [];
  if (replay !== null) {
    parts.push(`replay=${replay}`);
    if (position?.result === replay) parts.push(...replayLinkQuery(position));
  }
  if (settings.lanes !== null && settings.lanes.length > 0) {
    parts.push(`lanes=${formatLanes(settings.lanes)}`);
  }
  if (settings.mode !== null) parts.push(`mode=${settings.mode}`);
  if (settings.theme !== null) parts.push(`theme=${settings.theme}`);
  if (settings.language !== null) parts.push(`lang=${settings.language}`);
  if (settings.sound) parts.push('sound=on');
  const say = formatSay(settings.say);
  if (say !== null) parts.push(`say=${say}`);
  const tones = formatTones(settings.tones);
  if (tones !== null) parts.push(`tones=${tones}`);
  if (settings.speed !== defaultSpeed) parts.push(`speed=${settings.speed}`);
  if (!settings.winner) parts.push('winner=off');
  if (!settings.startLights) parts.push('start_lights=off');
  if (!settings.controls) parts.push('controls=off');
  if (!settings.logo) parts.push('track_logo=off');
  if (!settings.ownSounds) parts.push('own_sounds=off');
  if (!settings.slideshow) parts.push('slideshow=off');
  if (!settings.rain) parts.push('rain=off');
  if (settings.ghost !== 'off') parts.push(`ghost=${settings.ghost}`);
  parts.push(
    ...(settings.pending
      ? rawOptionsQuery(settings.options)
      : optionsQuery(ownSettings(settings.design), settings.options)),
  );
  const path = viewPath(settings.design);
  return parts.length === 0 ? path : `${path}?${parts.join('&')}`;
}

/** The link that replays saved result `result` in view `view` on the
 * display that opens it, with the view's settings at their defaults. The
 * views offered for it are those with lanes (`replayEntries` in the
 * directory). */
export function replayViewUrl(view: ViewId, result: number): string {
  return `${viewPath(view)}?replay=${result}`;
}

/** The address of a saved preset. */
export function presetUrl(slug: string): string {
  return `/preset/${encodeURIComponent(slug)}`;
}

/** View settings as a preset stores them: a JSON object, lanes counted
 * from 0. The view's own settings go into `options` only where there are
 * any to write, so that a preset of a view without them is stored as
 * before. */
export function presetSettings(settings: ViewSettings): Record<string, unknown> {
  const options = settings.pending
    ? { ...settings.options }
    : writtenOptions(ownSettings(settings.design), settings.options);
  return {
    design: settings.design,
    lanes: settings.lanes,
    mode: settings.mode,
    theme: settings.theme,
    language: settings.language,
    sound: settings.sound,
    say: [...settings.say],
    tones: [...settings.tones],
    speed: settings.speed,
    winner: settings.winner,
    start_lights: settings.startLights,
    controls: settings.controls,
    track_logo: settings.logo,
    own_sounds: settings.ownSounds,
    slideshow: settings.slideshow,
    rain: settings.rain,
    ghost: settings.ghost,
    ...(Object.keys(options).length > 0 ? { options } : {}),
  };
}

/** The view settings of a stored preset: missing or unknown values get their
 * defaults (the first view for an unknown one, but one that may be a
 * package's stays, pending), unknown fields are ignored.
 * A preset saved before the built-in views' ids had `slotpilot-` names its
 * view by an older name (`tv`), read as the view's id. A preset saved
 * before themes held its colour scheme in `theme` (`light` or `dark`);
 * without a `mode`, that is read as the colour scheme and the preset has
 * no theme of its own. The service keeps presets as they are; the next
 * save writes the new form. */
export function viewFromPreset(stored: unknown): ViewSettings {
  const value = (typeof stored === 'object' && stored !== null ? stored : {}) as Record<
    string,
    unknown
  >;
  const text = (key: string) => (typeof value[key] === 'string' ? (value[key] as string) : null);
  const known = designOf(text('design'));
  const pending = known === null && isPackageViewId(text('design'));
  const mode = text('mode');
  const theme = text('theme');
  const oldScheme = !isScheme(mode) && isScheme(theme);
  const language = text('language');
  const lanes = Array.isArray(value.lanes)
    ? [
        ...new Set(
          value.lanes.filter(
            (lane): lane is number => Number.isInteger(lane) && lane >= 0 && lane < MAX_LANES,
          ),
        ),
      ].sort((a, b) => a - b)
    : null;
  return {
    design: known ?? (pending ? text('design')! : defaultView().id),
    lanes,
    mode: isScheme(mode) ? mode : oldScheme ? theme : null,
    theme: oldScheme ? null : themeId(theme),
    language: isLanguage(language) ? language : null,
    sound: value.sound === true,
    say: Array.isArray(value.say) ? sayFrom(value.say) : [...defaultSay],
    tones: Array.isArray(value.tones) ? tonesFrom(value.tones) : [...defaultTones],
    speed: speedFrom(value.speed),
    winner: value.winner !== false,
    startLights: value.start_lights !== false,
    controls: value.controls !== false,
    logo: value.track_logo !== false,
    ownSounds: value.own_sounds !== false,
    slideshow: value.slideshow !== false,
    rain: value.rain !== false,
    ghost: ghostFrom(value.ghost),
    // A preset saved before views had own settings has no `options`.
    options: presetOptions(value.options),
    pending,
  };
}

/** What becomes of pending settings once the directory has the views of
 * packages: the view they name, if it is known now; else, as for any view
 * not known, the first view for a preset (`unknown: 'first'`) and `null`
 * for a link (`'chooser'`: the chooser opens). A layout that is off is not
 * known. The view's own settings stay as they came. Settings not pending
 * come back as they are. */
export function resolvePending(settings: ViewSettings, unknown: 'first'): ViewSettings;
export function resolvePending(settings: ViewSettings, unknown: 'chooser'): ViewSettings | null;
export function resolvePending(
  settings: ViewSettings,
  unknown: 'first' | 'chooser',
): ViewSettings | null;
export function resolvePending(
  settings: ViewSettings,
  unknown: 'first' | 'chooser',
): ViewSettings | null {
  if (!settings.pending) return settings;
  const design = resolveViewId(settings.design);
  if (design !== null) return { ...settings, design, pending: false };
  return unknown === 'first' ? { ...settings, design: defaultView().id, pending: false } : null;
}

/** The page a link opens once the directory has the views of packages:
 * for a view it named pending, that view if known now, else the chooser
 * with the rest of the link, as for any view not known. Every other route
 * as it is. */
export function resolveRoute(route: Route): Route {
  if (route.page !== 'view' || !route.settings.pending) return route;
  const settings = resolvePending(route.settings, 'chooser');
  if (settings !== null) return { ...route, settings };
  return { page: 'chooser', settings: { ...route.settings, design: null, pending: false } };
}
