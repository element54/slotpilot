// The interface a block is given. A block is a small view in one field of
// a layout: it has the view's interface (viewApi.ts) with the field's own
// area, the size of a design pixel there and its own settings in the
// layout. Like viewApi.ts it holds only types, published as it is for the
// blocks of plugins, which a guard test holds to.
// The frame's side is `BlockContext` (blockContext.svelte.ts), the
// directory of the blocks blockEntries.ts; see docs/development/views.md,
// "Blocks".

import type { FormValues } from '../form/described';
import type { ViewApi, ViewArea, ViewHandle, ViewPlugin } from './viewApi';

/**
 * The type of a block, by which a layout names it: a block built in by a
 * plain name (`clock`, `lane-cards`), a plugin's by its package's id and a
 * name, apart by a dot (`club.wind`). The forms are in blockEntries.ts.
 */
export type BlockType = string;

/**
 * A block as a module, as a view is one (`ViewModule`): `mount` shows it
 * in `target`, the element of its field, which the frame owns, and may be
 * called again after `unmount` at any time (another layout, another
 * variant of it, a screen covering it). The frame catches what `mount` and
 * `unmount` throw; the field then stays empty.
 */
export interface BlockModule {
  mount(target: HTMLElement, block: BlockApi): ViewHandle;
}

/** What a block is given: the view's interface, with what belongs to its
 * field in place of the view's. */
export interface BlockApi extends ViewApi {
  /** The area of the block's field, in CSS pixels. */
  readonly area: ViewArea;
  /** The CSS pixels of one design pixel of the layout's variant: the
   * layout is drawn for a size of reference and scaled to the screen. The
   * field's element has it too, as the custom property `--v` (in `px`). */
  readonly unit: number;
  /** The block's own settings in the layout, by the description of its
   * entry: each valid value given, else its default. */
  readonly options: Readonly<FormValues>;
  /** The plugin the block is of: its id, version and settings; `null` for
   * a block built in, also in a view of a plugin. */
  readonly plugin: ViewPlugin | null;
  /** What the service part of the block's own plugin published last;
   * `null` for none, and always for a block built in. */
  readonly pluginData: unknown;
}
