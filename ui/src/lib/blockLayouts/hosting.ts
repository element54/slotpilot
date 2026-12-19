// How a layout is drawn as a race view (views/LayoutView.svelte): the
// variant the screen shows, whether as a grid or as the stack of a view
// built in, its cells, each with a key of its own, and the CSS pixels of a
// design pixel (`layoutDrawing`); the mounting of a block in its field,
// which leaves the field empty for a block that fails or that there is
// none of (`BlockHosting`, which views/BlockHost.svelte drives); whether
// a missing or failed block is hinted at (`blockHint`); and where the image a
// block names is served (`blockImage`). Pure TypeScript, tested without a
// DOM. See docs/development/views.md, "Drawing a layout"
// and "Missing blocks".

import type { Role } from '../api';
import { ViewHosting, type HostState, type HostedModule, type ViewModuleOf } from '../views/host';
import type { ViewArea } from '../views/viewApi';
import type { BuiltinBlockApi } from '../views/viewContext.svelte';
import type { Arrangement, BuiltinLayout } from './builtin';
import { referenceSizes, type LayoutFile, type PlacedBlock, type VariantName } from './format';
import { cellStyle, gridStyle, variantFor } from './render';

/** A layout to draw: a package's, always drawn as a grid, or one of a view
 * built in, with its mark of how it is drawn. */
export type DrawnLayout = LayoutFile | BuiltinLayout;

/** A block's field as drawn. */
export interface LayoutCell {
  /** The cell's own key: the same while the screen only changes its size,
   * another for another variant or arrangement, so that the block is then
   * mounted anew. */
  readonly key: string;
  readonly block: PlacedBlock;
  /** The CSS that places it on the grid; empty in a stack. */
  readonly style: string;
}

/** A layout as drawn on a screen. */
export interface LayoutDrawing {
  readonly variant: VariantName;
  readonly arrangement: Arrangement;
  /** The class of the root a stack's blocks are the children of; `null`
   * for a grid. */
  readonly root: string | null;
  /** The CSS of the grid's element; empty for a stack, whose root has the
   * view's old styles. */
  readonly style: string;
  /** The CSS pixels of a design pixel: the screen's size against the
   * variant's size of reference, as `--v` is. */
  readonly unit: number;
  /** The blocks in their order, so a later one lies over an earlier one. */
  readonly cells: readonly LayoutCell[];
}

/** Whether `layout` is one of a view built in. A package's layout is never
 * taken for one, whatever else it names. */
function isBuiltin(layout: DrawnLayout): layout is BuiltinLayout {
  return !('variants' in layout) && 'layout' in layout;
}

/** How `layout` is drawn on a screen of `area`: the variant for the
 * screen's shape (`variantFor`), as a grid, or as a stack of its blocks in
 * its root for a view built in so marked, with a cell per block. */
export function layoutDrawing(layout: DrawnLayout, area: ViewArea): LayoutDrawing {
  const builtin = isBuiltin(layout) ? layout : null;
  const file = builtin?.layout ?? (layout as LayoutFile);
  const { name, variant } = variantFor(area, file);
  const stack = builtin?.arrangement === 'stack';
  const arrangement: Arrangement = stack ? 'stack' : 'grid';
  const size = referenceSizes[name];
  return {
    variant: name,
    arrangement,
    root: stack ? (builtin?.root ?? null) : null,
    style: stack ? '' : gridStyle(name, variant),
    unit: Math.min(area.width / size.width, area.height / size.height),
    cells: variant.blocks.map((block, index) => ({
      key: `${arrangement} ${name} ${index} ${block.block}`,
      block,
      style: stack ? '' : cellStyle(block),
    })),
  };
}

/** The files of a layout's package by their path in it, each with the
 * address it is served at (`LayoutDetail.files`); none for a layout built
 * in. */
export type LayoutFiles = Readonly<Record<string, string>>;

/** Where the image `block` names is served, by the files of its layout's
 * package (`files`); `null` for a block without an image, or one whose
 * image the package does not serve. Only the blocks `image` and `logo` may
 * name one (the format's rule). */
export function blockImage(block: PlacedBlock, files: LayoutFiles): string | null {
  const path = block.image;
  if (path === undefined) return null;
  return Object.hasOwn(files, path) ? files[path] : null;
}

/** A module of a block as the frame mounts it: one built in, with what
 * only those get besides the interface, or any `BlockModule`. */
export type BlockModuleOf = ViewModuleOf<BuiltinBlockApi>;

/** A module of a block as a field shows it: at hand, or a plugin's, loaded
 * first (`DeferredModule`). */
export type HostedBlockModule = HostedModule<BuiltinBlockApi>;

/** Whether nothing is mounted in a field, a block is, the last one failed
 * to mount, or there is no block of the type the layout names. */
export type BlockState = HostState | 'missing';

/** Mounts a block at a time in its field's element, as `ViewHosting` mounts
 * a view, a plugin's once its module came: another block unmounts the one
 * shown first, what a block throws (or a module that does not load) goes
 * to the console and empties the field, and a block that failed is not
 * tried again until another is to be shown. A block there is none of
 * (`null`) leaves the field empty, as `missing`. */
export class BlockHosting {
  #hosting: ViewHosting<BuiltinBlockApi>;
  #onstate: (state: BlockState) => void;
  #missing = false;

  /** `onstate` hears of every change of `state`. */
  constructor(target: HTMLElement, onstate: (state: BlockState) => void = () => {}) {
    this.#onstate = onstate;
    this.#hosting = new ViewHosting<BuiltinBlockApi>(
      target,
      (state) => this.#onstate(state),
      'A block',
    );
  }

  get state(): BlockState {
    return this.#missing ? 'missing' : this.#hosting.state;
  }

  /** Shows `module` with `block` in place of what was shown; `null` for a
   * type there is no block of. */
  show(module: HostedBlockModule | null, block: BuiltinBlockApi): void {
    if (module === null) {
      if (this.#missing) return;
      this.#hosting.clear();
      this.#missing = true;
      this.#onstate('missing');
      return;
    }
    if (this.#missing) {
      this.#missing = false;
      this.#onstate(this.#hosting.state);
    }
    this.#hosting.show(module, block);
  }

  /** Unmounts the block shown, if any. */
  clear(): void {
    const was = this.state;
    this.#missing = false;
    this.#hosting.clear();
    if (was === 'missing') this.#onstate('empty');
  }
}

/** The small hint a field shows at its block: that it is missing (a type
 * there is no block of) or that it failed (its module did not load, or it
 * threw when it mounted); `null` for none. Only an administrator logged in
 * sees it, never in a preview (there the editor marks the block). */
export function blockHint(
  state: BlockState,
  login: Role | null,
  preview: boolean,
): 'missing' | 'failed' | null {
  if (login !== 'admin' || preview) return null;
  return state === 'missing' || state === 'failed' ? state : null;
}
