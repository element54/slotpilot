// The names and ids of the race views built into SlotPilot. This module has
// no imports and only TypeScript syntax that can be stripped, so that the
// scripts under `ui/scripts/` can load it with plain Node
// (`../src/lib/views/viewIds.ts`) as well as the app and its tests. The
// directory of the views (`directory.ts`) builds its entries on it; the
// scripts read only this. See docs/development/views.md.

/** The built-in views by their short names, in the order of the arrow keys. */
export const builtinViewNames = [
  'tv',
  'tower',
  'cockpit',
  'columns',
  'phone',
  'sport',
  'chrono',
  'vintage',
  'boards',
  'bracket',
  'chaos',
] as const;
export type BuiltinViewName = (typeof builtinViewNames)[number];

/** The views whose short name alone, their name before the ids had
 * `slotpilot-`, old links, QR codes, bookmarks and presets still hold: an
 * alias never to be dropped. No view built in later joins them. */
export const aliasedViewNames: readonly BuiltinViewName[] = [
  'tv',
  'tower',
  'cockpit',
  'columns',
  'phone',
  'sport',
  'chrono',
  'vintage',
  'bracket',
  'chaos',
];

/** The start of the ids of everything built into the program, views as
 * well as themes; no package in the data folder may have it. */
const BUILTIN_PREFIX = 'slotpilot-';

/** The id of a built-in view: `slotpilot-<name>`. */
export const builtinViewId = (name: BuiltinViewName) => `${BUILTIN_PREFIX}${name}` as const;

/** The id the layout editor's preview opens: the draft it is sent, drawn
 * as a race view, only in a preview's frame (`preview=1`). It has the
 * prefix of what is built in, so no package can take it. */
export const LAYOUT_DRAFT_VIEW = `${BUILTIN_PREFIX}layout-draft`;

/** The short name of a built-in view's id, as picture file names and i18n
 * keys use it: the id without `slotpilot-` (`slotpilot-tv` and `tv` give
 * `tv`). */
export function shortName(id: string): string {
  return id.startsWith(BUILTIN_PREFIX) ? id.slice(BUILTIN_PREFIX.length) : id;
}
