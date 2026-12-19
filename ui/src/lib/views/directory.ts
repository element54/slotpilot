// The directory of the race views: one entry per view, with its id, the
// older names still understood, its names in the UI, its group in the
// chooser, its icon, its shape and what it can do. Everything that asks
// about a view (the chooser, the menu, links and presets, the arrow keys
// and swipes, the slide show, rain, ghost, the warning of a lost
// connection, race control's commands, previews and replays) asks here,
// never by comparing a view's id with a name. The views built into
// SlotPilot come first; the layouts of packages follow them once the page
// has loaded them (`registerPackageEntries`, lib/views/packages.svelte.ts).
// The lookups are synchronous; each reads the revision of the entries as
// state, so that what the UI derives from them follows a change. See
// docs/development/views.md.

import type { LucideIcon } from '@lucide/svelte';
import Clock3 from '@lucide/svelte/icons/clock-3';
import CircleGauge from '@lucide/svelte/icons/circle-gauge';
import Columns3 from '@lucide/svelte/icons/columns-3';
import Gauge from '@lucide/svelte/icons/gauge';
import LayoutDashboard from '@lucide/svelte/icons/layout-dashboard';
import ListOrdered from '@lucide/svelte/icons/list-ordered';
import Network from '@lucide/svelte/icons/network';
import Siren from '@lucide/svelte/icons/siren';
import Smartphone from '@lucide/svelte/icons/smartphone';
import Timer from '@lucide/svelte/icons/timer';
import Tv from '@lucide/svelte/icons/tv';
import type { LayoutDetail } from '../api';
import { isReservedId } from '../appearance/validate';
import { builtinLayout, type BuiltinLayout } from '../blockLayouts/builtin';
import type { LayoutFile } from '../blockLayouts/format';
import { layoutCapabilities } from '../blockLayouts/render';
import { readLayout } from '../blockLayouts/validate';
import type { FormDescription } from '../form/described';
import type { Label, MessageKey } from '../i18n';
import { entriesRevision } from './entriesRevision.svelte';
import type { ViewId } from './viewApi';
import {
  LAYOUT_DRAFT_VIEW,
  builtinViewId,
  builtinViewNames,
  type BuiltinViewName,
} from './viewIds';

/** The id of a view (`viewApi.ts`), for the readers of the directory. */
export type { ViewId };

/** The groups the chooser offers the views in, in its order: big screens,
 * the drivers' own, the analog ones and the others, then the layouts of
 * one's own. */
export const viewGroupIds = ['big', 'driver', 'analog', 'other', 'own'] as const;
/** The group of a view in the chooser. */
export type ViewGroup = (typeof viewGroupIds)[number];
/** The groups of the views built in. */
type BuiltinGroup = Exclude<ViewGroup, 'own'>;
const builtinGroupIds = viewGroupIds.filter((group): group is BuiltinGroup => group !== 'own');

/** The kinds of field the own settings of a view or a block may have. */
export const viewSettingKinds = ['text', 'number', 'choice', 'color', 'switch'] as const;

/** The form of the key of a view's own setting. */
export const SETTING_KEY = /^[a-z][a-z0-9_]{0,31}$/;

export interface ViewEntry {
  /** The id links, presets and the menu name the view by. */
  id: ViewId;
  /** Older names still understood in links and presets, never written;
   * they are never to be dropped. */
  aliases: readonly string[];
  /** Built into SlotPilot, or a layout of a package. */
  kind: 'builtin' | 'layout';
  /** Its names in the UI: in the menu and titles, on its tile in the
   * chooser (without what its group already says), and the tile's note;
   * texts of SlotPilot by their keys, a layout's by its own name
   * (`labelText` in i18n.ts). */
  names: { title: Label; tile: Label; note: Label };
  /** Its group in the chooser. */
  group: ViewGroup;
  icon: LucideIcon;
  /** The shape of screen it is made for: a big screen across, one upright,
   * a phone. */
  shape: 'wide' | 'tall' | 'phone';
  /** Whether it shows lanes, and so has lanes, speeds, sound, the start
   * lights and the winner screen to choose. */
  lanes: boolean;
  /** Whether the arrow keys and swipes step to it and from it. */
  rotation: boolean;
  /** Whether it may show the ghost in practice and qualifying. */
  ghost: boolean;
  /** Whether the rain falls over it while it rains. */
  rain: boolean;
  /** Whether the slide show covers it while nothing is under way. */
  slideshow: boolean;
  /** Whether its header shows the track's logo. */
  trackLogo: boolean;
  /** How the frame's result screens look over it. */
  resultLook: 'standard' | 'vintage';
  /** Whether the frame's screens (bracket and evening results, slide show,
   * no lanes, winner and heat) cover it; if not, it comes before them. */
  covered: boolean;
  /** When it warns of a lost connection with a sound: never, always (a
   * device of its own), or only while a run is under way. */
  lostConnection: 'none' | 'always' | 'during_run';
  /** How its lanes are chosen: by the link, or picked on the display. */
  laneChoice: 'link' | 'pick';
  /** Where race control's commands show on it: the frame's overlay, the
   * phone's own buttons beside it, the frame's footer, in place of the
   * chaos button (without keys), or in a block of a layout (no overlay). */
  controls: 'overlay' | 'phone' | 'footer' | 'chaos' | 'block';
  /** Whether the display is armed first, before it acts on a press. */
  arming: boolean;
  /** Where the start lights show while they count down: the frame's over
   * the view, or a block of a layout that shows them in every variant
   * (`block`), so the frame's stay away. */
  startLights: 'frame' | 'block';
  /** A line the chooser shows under the tiles while it is chosen. */
  hint: MessageKey | null;
  /** Its own settings; none for those built in. */
  settings: FormDescription;
  /** The layout of a view built in that is made of blocks, which it is
   * drawn as, and which can be copied as a layout of one's own; `null`
   * for the others. */
  layout: BuiltinLayout | null;
  /** The layout of a package as `GET /api/views` gives it, which the view
   * is drawn from (its layout and the addresses of its images); `null`
   * for the views built in. */
  layoutPackage: PackageLayout | null;
}

/** The layout of a package as `GET /api/views` gives it, its layout as
 * this UI read it (`readLayout`). */
export type PackageLayout = Omit<LayoutDetail, 'layout'> & { layout: LayoutFile };

/** The groups' views in the order of their tiles in the chooser; each
 * built-in view is in exactly one (checked when compiled and by a test). */
const groupTiles = {
  big: ['tv', 'tower'],
  driver: ['cockpit', 'columns', 'phone'],
  analog: ['sport', 'chrono', 'vintage'],
  other: ['chaos', 'bracket'],
} as const satisfies Record<BuiltinGroup, readonly BuiltinViewName[]>;

// Fails to compile when a built-in view is in no group.
type Ungrouped = Exclude<BuiltinViewName, (typeof groupTiles)[BuiltinGroup][number]>;
const allGrouped: [Ungrouped] extends [never] ? true : Ungrouped = true;
void allGrouped;

type Capabilities = Omit<
  ViewEntry,
  'id' | 'aliases' | 'kind' | 'names' | 'group' | 'settings' | 'layout' | 'layoutPackage'
>;

/** A view with lanes and none of the extras. */
const withLanes = {
  shape: 'wide',
  lanes: true,
  rotation: true,
  ghost: false,
  rain: false,
  slideshow: false,
  trackLogo: false,
  resultLook: 'standard',
  covered: true,
  lostConnection: 'none',
  laneChoice: 'link',
  controls: 'overlay',
  arming: false,
  startLights: 'frame',
  hint: null,
} as const satisfies Omit<Capabilities, 'icon'>;

/** What the views built in can do. */
const builtins: Record<BuiltinViewName, Capabilities> = {
  tv: { ...withLanes, icon: Tv, rain: true, slideshow: true, trackLogo: true },
  tower: { ...withLanes, icon: ListOrdered, shape: 'tall', slideshow: true, trackLogo: true },
  cockpit: { ...withLanes, icon: Gauge, ghost: true, rain: true, slideshow: true },
  columns: { ...withLanes, icon: Columns3, ghost: true, rain: true, slideshow: true },
  phone: {
    ...withLanes,
    icon: Smartphone,
    shape: 'phone',
    ghost: true,
    lostConnection: 'during_run',
    laneChoice: 'pick',
    controls: 'phone',
  },
  sport: { ...withLanes, icon: CircleGauge, rain: true, slideshow: true, trackLogo: true },
  chrono: { ...withLanes, icon: Timer, rain: true, slideshow: true, trackLogo: true },
  vintage: {
    ...withLanes,
    icon: Clock3,
    rain: true,
    slideshow: true,
    trackLogo: true,
    resultLook: 'vintage',
  },
  // The bracket of a race with one, never covered by the frame's screens;
  // race control's commands are in its footer.
  bracket: {
    ...withLanes,
    icon: Network,
    lanes: false,
    rotation: false,
    covered: false,
    trackLogo: true,
    controls: 'footer',
    hint: 'view.bracket_hint',
  },
  // A chaos button over the whole screen with the race's state above it:
  // a device of its own, armed first, never covered.
  chaos: {
    ...withLanes,
    icon: Siren,
    lanes: false,
    rotation: false,
    covered: false,
    lostConnection: 'always',
    controls: 'chaos',
    arming: true,
    hint: 'view.chaos_hint',
  },
};

const groupOf = (name: BuiltinViewName): BuiltinGroup =>
  builtinGroupIds.find((group) => (groupTiles[group] as readonly string[]).includes(name))!;

const builtinEntries: readonly ViewEntry[] = builtinViewNames.map((name) => ({
  id: builtinViewId(name),
  // Its name before the ids had `slotpilot-`, which old links, QR codes,
  // bookmarks and presets still hold: never to be dropped.
  aliases: [name],
  kind: 'builtin',
  names: {
    title: { key: `view.design.${name}` },
    tile: { key: `view.design_tile.${name}` },
    note: { key: `view.design_note.${name}` },
  },
  group: groupOf(name),
  ...builtins[name],
  settings: [],
  layout: builtinLayout(name),
  layoutPackage: null,
}));

const builtinById = new Map(builtinEntries.map((entry) => [entry.id, entry]));
const byAlias = new Map(
  builtinEntries.flatMap((entry) => entry.aliases.map((alias) => [alias, entry])),
);
const builtinGroups: readonly ChooserGroup[] = builtinGroupIds.map((id) => ({
  id,
  entries: groupTiles[id].map((name) => builtinById.get(builtinViewId(name))!),
}));

/** A group of the chooser with its views in the order of their tiles. */
export interface ChooserGroup {
  id: ViewGroup;
  entries: readonly ViewEntry[];
}

/** The entry of the layout of a package: named by the package, in the
 * group `own`, with what its blocks let it do (`layoutCapabilities`);
 * `null` for one whose id is reserved for what is built in, or whose
 * layout this UI cannot read. */
function layoutEntry(detail: LayoutDetail): ViewEntry | null {
  return isReservedId(detail.id) ? null : entryOfLayout(detail.id, detail);
}

/** The entry of the layout editor's draft (`detail`, as `previewDetail`
 * gives it) in its preview, under the id `LAYOUT_DRAFT_VIEW`: as a
 * package's layout, with what its blocks let it do; `null` for one this
 * UI cannot read. It is in no list of the directory. */
export function layoutDraftEntry(detail: LayoutDetail): ViewEntry | null {
  return entryOfLayout(LAYOUT_DRAFT_VIEW, detail);
}

function entryOfLayout(id: ViewId, detail: LayoutDetail): ViewEntry | null {
  const layout = readLayout(detail.layout);
  if (layout === null) return null;
  const name: Label = { text: detail.name };
  return {
    id,
    aliases: [],
    kind: 'layout',
    names: { title: name, tile: name, note: { key: 'view_packages.layout_note' } },
    group: 'own',
    icon: LayoutDashboard,
    ...layoutCapabilities(layout),
    settings: [],
    layout: null,
    layoutPackage: { ...detail, layout },
  };
}

/** The lists the lookups read, made anew only when the entries change. */
interface Lists {
  entries: readonly ViewEntry[];
  byId: ReadonlyMap<ViewId, ViewEntry>;
  rotation: readonly ViewId[];
  withLanes: readonly ViewEntry[];
  groups: readonly ChooserGroup[];
}

function listsOf(entries: readonly ViewEntry[]): Lists {
  const own = entries.filter((entry) => entry.group === 'own');
  return {
    groups: own.length === 0 ? builtinGroups : [...builtinGroups, { id: 'own', entries: own }],
    entries,
    byId: new Map(entries.map((entry) => [entry.id, entry])),
    rotation: entries.filter((entry) => entry.rotation).map((entry) => entry.id),
    withLanes: entries.filter((entry) => entry.lanes),
  };
}

let lists = listsOf(builtinEntries);

/** The lists, read as state: what reads them in a derivation or an effect
 * is run again when the entries change. */
function current(): Lists {
  void entriesRevision.current;
  return lists;
}

/** Puts the views of packages into the directory, in place of those put
 * there before: the layouts of `packages` (as `GET /api/views` gives them,
 * those that are on and usable), after the views built in, in the order
 * given. A layout with a reserved id or one this UI cannot read is left
 * out, as is one whose id came before. */
export function registerPackageEntries(packages: { layouts: readonly LayoutDetail[] }): void {
  const seen = new Set(builtinEntries.map((entry) => entry.id));
  const added: ViewEntry[] = [];
  for (const detail of packages.layouts) {
    const entry = layoutEntry(detail);
    if (entry === null || seen.has(entry.id)) continue;
    seen.add(entry.id);
    added.push(entry);
  }
  lists = listsOf([...builtinEntries, ...added]);
  entriesRevision.current += 1;
}

/** Every view, in the order of the arrow keys and the menu: those built
 * in, then those of packages. */
export function viewEntries(): readonly ViewEntry[] {
  return current().entries;
}

/** The view with id `id`, `null` if there is none; an alias is no id
 * here (`resolveViewId`). */
export function viewEntry(id: ViewId): ViewEntry | null {
  return current().byId.get(id) ?? null;
}

/** Whether `value` is the id of a view. */
export function isViewId(value: string | null | undefined): value is ViewId {
  return value !== null && value !== undefined && current().byId.has(value);
}

/** The id of the view a link or preset names by its id or by an older
 * name; `null` if it names none. */
export function resolveViewId(idOrAlias: string | null | undefined): ViewId | null {
  if (idOrAlias === null || idOrAlias === undefined) return null;
  return (current().byId.get(idOrAlias) ?? byAlias.get(idOrAlias))?.id ?? null;
}

/** The views the arrow keys and swipes step through, in a circle. */
export function rotationOf(): readonly ViewId[] {
  return current().rotation;
}

/** The views a saved run can be replayed in on a display alone: those with
 * lanes. */
export function replayEntries(): readonly ViewEntry[] {
  return current().withLanes;
}

/** The view a preset without a known view shows, and the chooser offers
 * first: the first one, the TV big screen. */
export function defaultView(): ViewEntry {
  return builtinEntries[0];
}

/** The chooser's groups in its order, each with its views in the order of
 * their tiles: those of the views built in, then, if there are any, the
 * layouts of packages (`own`) in the order of `viewEntries()`. */
export function viewGroups(): readonly ChooserGroup[] {
  return current().groups;
}

/** Whether a view's own settings keep the rules: fields of the kinds of
 * `viewSettingKinds` only, with keys of `a-z 0-9 _` (starting with a
 * letter, at most 32), each key once. */
export function settingsFit(settings: FormDescription): boolean {
  const fields = settings.flatMap((entry) => (entry.type === 'group' ? entry.fields : [entry]));
  const keys = fields.map((field) => field.key);
  return (
    fields.every(
      (field) =>
        (viewSettingKinds as readonly string[]).includes(field.type) && SETTING_KEY.test(field.key),
    ) && new Set(keys).size === keys.length
  );
}
