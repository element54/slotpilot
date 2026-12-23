// How a layout is drawn: the variant a screen shows, the CSS of its grid
// and of each block's cell, and what a layout can do as a race view. A
// layout of a package is always drawn as a grid; a view built in may be
// drawn as the stack of its old parts instead (`builtin.ts`). See
// docs/development/views.md, "The layout format in the UI".

import { blockEntry, type BlockEntry } from '../views/blockEntries';
import type { ViewArea } from '../views/viewApi';
import type { ViewEntry } from '../views/directory';
import {
  presentVariants,
  referenceSizes,
  type LayoutFile,
  type PlacedBlock,
  type Variant,
  type VariantName,
} from './format';

/** Screens higher than wide and narrower than this, in CSS pixels, show
 * the variant `phone`. */
export const PHONE_WIDTH = 600;

/** The blocks whose layout may show the ghost: the ghost's own, and the
 * driver cockpit's cards and columns and the lane boards with their ghost
 * bars. */
const GHOST_BLOCKS: readonly string[] = [
  'ghost',
  'cockpit-cards',
  'cockpit-columns',
  'lane-boards',
];
/** The type of the block that shows the start lights. */
const START_LIGHTS_BLOCK = 'start-lights';
/** The block of race control's buttons. */
export const RACE_CONTROL_BLOCK = 'race-control';
/** The block of the phone view. */
export const PHONE_BLOCK = 'phone';
/** The block of the chaos button. */
export const CHAOS_BUTTON_BLOCK = 'chaos-button';

/** The variant `layout` shows on a screen of `area`, by its shape: `wide`
 * when it is at least as wide as high, otherwise `phone` under
 * `PHONE_WIDTH` and `tall` above. A variant the layout lacks falls back to
 * `tall`, then to `wide`. */
export function variantFor(
  area: ViewArea,
  layout: LayoutFile,
): { name: VariantName; variant: Variant } {
  const { tall, phone } = layout.variants;
  if (area.width < area.height) {
    if (area.width < PHONE_WIDTH && phone !== undefined) return { name: 'phone', variant: phone };
    if (tall !== undefined) return { name: 'tall', variant: tall };
  }
  return { name: 'wide', variant: layout.variants.wide };
}

/** A length of `pixels` design pixels in CSS. */
const design = (pixels: number) => (pixels === 0 ? '0' : `calc(${pixels} * var(--v))`);

/** The tracks of `count` rows or columns, those of `fit` as large as their
 * content, the others sharing the room left equally. */
const tracks = (count: number, fit: readonly number[]) =>
  Array.from({ length: count }, (_, index) =>
    fit.includes(index) ? 'auto' : 'minmax(0, 1fr)',
  ).join(' ');

/** The CSS of the element that holds `variant` (named `name`) as a grid:
 * the CSS pixels of a design pixel as `--v`, a design pixel drawn as large
 * as the window allows for the variant's size of reference (a layout
 * always fills a whole page), the grid's columns and rows, its padding and
 * gap. */
export function gridStyle(name: VariantName, variant: Variant): string {
  const { width, height } = referenceSizes[name];
  return [
    `--v: min(100vw / ${width}, 100vh / ${height})`,
    'display: grid',
    `grid-template-columns: ${tracks(variant.columns, variant.fit_columns)}`,
    `grid-template-rows: ${tracks(variant.rows, variant.fit_rows)}`,
    `padding: ${design(variant.padding[0])} ${design(variant.padding[1])}`,
    `gap: ${design(variant.gap)}`,
  ].join('; ');
}

/** The CSS that places `block` on its cells of the grid. */
export function cellStyle(block: PlacedBlock): string {
  return `grid-column: ${block.x + 1} / span ${block.w}; grid-row: ${block.y + 1} / span ${block.h}`;
}

/** What a layout can do as a race view: the fields of a view's entry in
 * the directory (`ViewEntry`) that say so. `controls` may be `block`: race
 * control's buttons are in a block of the layout, not over it. */
export type LayoutCapabilities = Omit<
  ViewEntry,
  | 'id'
  | 'aliases'
  | 'kind'
  | 'names'
  | 'group'
  | 'icon'
  | 'settings'
  | 'layout'
  | 'layoutPackage'
  | 'pluginView'
>;

/** What `layout` can do: what the TV big screen can, but
 * - race control's buttons in a block of its own (`controls: 'block'`, no
 *   overlay) when every variant has the block `race-control`;
 * - else, when every variant has the phone, what the phone view does: the
 *   phone's own buttons (`controls: 'phone'`), its lanes picked on the
 *   display and a warning of a lost connection during a run;
 * - else, when every variant has the chaos button, what the chaos view
 *   does: race control's buttons in its place (`controls: 'chaos'`, no
 *   overlay, no keys);
 * - a warning of a lost connection always when every variant has the chaos
 *   button;
 * - never covered by the frame's screens (winner, heat, slide show, no
 *   lanes; `covered: false`), and so no slide show, when any variant has
 *   the chaos button, as the chaos view: nothing may lie over the button;
 * - the ghost when a variant has the ghost's block, the cockpit's cards
 *   or columns, or the phone;
 * - the start lights in a block of its own (`startLights: 'block'`, not
 *   the frame's over it) when every variant has the block of the start
 *   lights.
 * Only blocks in every variant count for the commands: a variant without
 * them would otherwise leave race control without its buttons.
 * `entryOf` finds a block's entry (`blockEntry`); a type there is none of
 * counts as no block. */
export function layoutCapabilities(
  layout: LayoutFile,
  entryOf: (type: string) => BlockEntry | null = blockEntry,
): LayoutCapabilities {
  const variants = presentVariants(layout);
  const blocks = variants.flatMap(({ variant }) => variant.blocks);
  const inAll = (type: string) =>
    variants.every(({ variant }) => variant.blocks.some((block) => block.block === type));
  const known = (type: string) => entryOf(type) !== null;
  const anyHas = (type: string) => known(type) && blocks.some((block) => block.block === type);
  const everyHas = (type: string) => known(type) && inAll(type);
  const ownBar = everyHas(RACE_CONTROL_BLOCK);
  const phone = everyHas(PHONE_BLOCK);
  const chaos = everyHas(CHAOS_BUTTON_BLOCK);
  const anyChaos = anyHas(CHAOS_BUTTON_BLOCK);
  return {
    shape: 'wide',
    lanes: true,
    rotation: true,
    ghost: blocks.some((block) => GHOST_BLOCKS.includes(block.block)) || anyHas(PHONE_BLOCK),
    rain: true,
    slideshow: !anyChaos,
    logo: true,
    resultLook: 'standard',
    covered: !anyChaos,
    lostConnection: chaos ? 'always' : phone ? 'during_run' : 'none',
    laneChoice: phone ? 'pick' : 'link',
    controls: ownBar ? 'block' : phone ? 'phone' : chaos ? 'chaos' : 'overlay',
    arming: false,
    startLights: inAll(START_LIGHTS_BLOCK) ? 'block' : 'frame',
    hint: null,
  };
}
