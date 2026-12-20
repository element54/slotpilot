// The format of a layout, a race view of one's own that a package of the
// kind `layout` carries in its manifest's `layout`, as the service reads
// it (crates/slotpilot-store/src/layout_file.rs): up to three variants by
// the shape of the screen, each a grid of cells with blocks placed on it.
// The limits are the service's (a test holds them equal), the starter
// layout is the very file the service reads. The checks are in
// `validate.ts`, drawing in `render.ts`. See docs/development/views.md,
// "The layout format in the UI".

import { limits } from '../limits';
import starterFile from '../../../../schemas/examples/extension.v1.layout-starter.json';
import type { BlockType } from '../views/blockApi';

/** The most columns or rows of a grid. */
export const MAX_GRID = limits.layout_grid;
/** The most blocks of a variant. */
export const MAX_BLOCKS = limits.layout_blocks;
/** The most padding and gap, in design pixels. */
export const MAX_SPACING = limits.layout_spacing;
/** The most settings of a block. */
export const MAX_SETTINGS = limits.layout_settings;
/** The most characters of a setting's text. */
export const MAX_SETTING_TEXT_CHARS = limits.layout_setting_text_chars;
/** The blocks that may name an image of the package. */
export const IMAGE_BLOCKS: readonly BlockType[] = ['image', 'logo'];

/** The variants of a layout by the shape of the screen, in their order:
 * `wide` (at least as wide as high, every layout has it), `tall` (higher
 * than wide) and `phone` (higher than wide and narrower than 600 pixels). */
export const variantNames = ['wide', 'tall', 'phone'] as const;
export type VariantName = (typeof variantNames)[number];

/** A size in design pixels. */
export interface DesignSize {
  readonly width: number;
  readonly height: number;
}

/** The size each variant is made for: a design pixel is drawn as large as
 * the screen allows. */
export const referenceSizes: Readonly<Record<VariantName, DesignSize>> = {
  wide: { width: 1600, height: 900 },
  tall: { width: 900, height: 1600 },
  phone: { width: 390, height: 844 },
};

/** The value of a block's setting: a text, a number, or yes or no. */
export type SettingValue = string | number | boolean;

/** A block and the cells it covers. */
export interface PlacedBlock {
  /** Its type: one built in (`clock`) or a plugin's (`<package-id>.<name>`). */
  readonly block: BlockType;
  /** Its first column and row, from 0. */
  readonly x: number;
  readonly y: number;
  /** How many columns and rows it spans, at least 1. */
  readonly w: number;
  readonly h: number;
  /** An image of the package, only for `IMAGE_BLOCKS`. */
  readonly image?: string;
  /** Its settings by key; left out when there are none. */
  readonly settings?: Readonly<Record<string, SettingValue>>;
}

/** A grid with its blocks, every value given (as `readLayout` and the
 * service write it). */
export interface Variant {
  /** 1 to `MAX_GRID`. */
  readonly columns: number;
  readonly rows: number;
  /** Rows and columns, from 0, that take the size of their content; the
   * others share the room left equally. */
  readonly fit_rows: readonly number[];
  readonly fit_columns: readonly number[];
  /** The room around the grid in design pixels: top and bottom, then left
   * and right. */
  readonly padding: readonly [number, number];
  /** The room between two cells in design pixels. */
  readonly gap: number;
  /** Drawn in their order, so a later one lies over an earlier one. */
  readonly blocks: readonly PlacedBlock[];
}

/** A layout as a package carries it, every value given. A layout of a
 * package is always drawn as a grid; how a view built in is drawn is no
 * part of it (`builtin.ts`). */
export interface LayoutFile {
  readonly variants: {
    readonly wide: Variant;
    readonly tall?: Variant;
    readonly phone?: Variant;
  };
}

/** The variants `layout` has, in the order of `variantNames`. */
export function presentVariants(layout: LayoutFile): { name: VariantName; variant: Variant }[] {
  return variantNames.flatMap((name) => {
    const variant = layout.variants[name];
    return variant === undefined ? [] : [{ name, variant }];
  });
}

/** The layout a new one starts with: the logo, the clock, the lane cards
 * and the standings, in all three variants, without files. It is the
 * example `extension.v1.layout-starter.json`, which the service reads as
 * well; each call gives a copy of its own. */
export function starterLayout(): LayoutFile {
  // JSON gives lists where the format has pairs; a test holds the file to
  // the rules.
  const { id: _id, name: _name, ...layout } = starterFile.layouts[0]!;
  return structuredClone(layout) as unknown as LayoutFile;
}
