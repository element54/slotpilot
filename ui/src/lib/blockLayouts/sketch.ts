// The sketch of a layout: where each block of a variant lies, as plain
// rectangles in a small box, each in the colour of its group in the
// editor's palette. The view chooser's tiles show it for a layout of one's
// own in place of a live preview, as their sketches of the views built in
// are no screenshots either (views/LayoutSketch.svelte draws it). Every
// row and column takes an equal share of the room, also one sized by its
// content (`fit_rows`, `fit_columns`), which only the drawn blocks know.
// See docs/development/ui.md, "Race views".

import { blockEntry, type BlockGroup } from '../views/blockEntries';
import { referenceSizes, type LayoutFile, type Variant, type VariantName } from './format';

/** The longer side of a sketch, as long as the sketches of the views built
 * in are wide (`DesignPreview.svelte`). */
export const SKETCH_SIZE = 160;

/** The colour of a block in the sketch: its group in the palette, or
 * `missing` for a type no block has. */
export type SketchTone = BlockGroup | 'missing';

/** A block of the sketch, in the sketch's units. */
export interface SketchBlock {
  type: string;
  tone: SketchTone;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface LayoutSketchOf {
  /** The variant sketched. */
  variant: VariantName;
  /** The size of the sketch: its variant's size of reference, its longer
   * side `SKETCH_SIZE`. */
  width: number;
  height: number;
  /** In the order they are drawn, the later over the earlier. */
  blocks: SketchBlock[];
}

/** The variant of `layout` a sketch of `name` shows: that one, else as a
 * screen falls back (`variantFor` in render.ts): `tall`, then `wide`. */
function variantOf(layout: LayoutFile, name: VariantName): { name: VariantName; variant: Variant } {
  const { tall, phone } = layout.variants;
  if (name === 'phone' && phone !== undefined) return { name, variant: phone };
  if (name !== 'wide' && tall !== undefined) return { name: 'tall', variant: tall };
  return { name: 'wide', variant: layout.variants.wide };
}

/** `value` to a tenth, enough for a sketch. */
const tenth = (value: number) => Math.round(value * 10) / 10;

/** The sketch of `layout`'s variant `name` (`wide` by default), the
 * groups of its blocks found by `entryOf` (`blockEntry`). */
export function layoutSketch(
  layout: LayoutFile,
  name: VariantName = 'wide',
  entryOf: (type: string) => { group: BlockGroup } | null = blockEntry,
): LayoutSketchOf {
  const shown = variantOf(layout, name);
  const { columns, rows, padding, gap, blocks } = shown.variant;
  const size = referenceSizes[shown.name];
  const scale = SKETCH_SIZE / Math.max(size.width, size.height);
  // The share of one column and one row, in design pixels.
  const cell = (room: number, count: number) => Math.max(0, (room - (count - 1) * gap) / count);
  const column = cell(size.width - 2 * padding[1], columns);
  const row = cell(size.height - 2 * padding[0], rows);
  const along = (start: number, from: number, share: number, span: number) => ({
    at: tenth((start + from * (share + gap)) * scale),
    length: tenth((span * share + (span - 1) * gap) * scale),
  });
  return {
    variant: shown.name,
    width: tenth(size.width * scale),
    height: tenth(size.height * scale),
    blocks: blocks.map((block) => {
      const across = along(padding[1], block.x, column, block.w);
      const down = along(padding[0], block.y, row, block.h);
      return {
        type: block.block,
        tone: entryOf(block.block)?.group ?? 'missing',
        x: across.at,
        y: down.at,
        width: across.length,
        height: down.length,
      };
    }),
  };
}
