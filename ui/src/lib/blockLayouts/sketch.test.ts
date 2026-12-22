import { describe, expect, it } from 'vitest';
import { starterLayout, type LayoutFile, type Variant } from './format';
import { layoutSketch, SKETCH_SIZE } from './sketch';

const { wide, tall } = starterLayout().variants;
const only = (variants: LayoutFile['variants']): LayoutFile => ({ variants });

/** A variant of one row and `columns` columns with `blocks`. */
const grid = (
  columns: number,
  blocks: Variant['blocks'],
  more: Partial<Variant> = {},
): Variant => ({
  columns,
  rows: 1,
  fit_rows: [],
  fit_columns: [],
  padding: [0, 0],
  gap: 0,
  blocks,
  ...more,
});

describe('the sketch of a layout', () => {
  it('draws the wide variant in a box as the tiles of the views built in', () => {
    const sketch = layoutSketch(starterLayout());
    expect(SKETCH_SIZE).toBe(160);
    expect(sketch).toMatchObject({ variant: 'wide', width: 160, height: 90 });
    expect(sketch.blocks.map((block) => block.type)).toEqual(
      wide.blocks.map((block) => block.block),
    );
  });

  it('places each block on its cells, inside the padding, with the gaps between', () => {
    const [logo, clock, cards, standings] = layoutSketch(starterLayout()).blocks;
    // Padding 32 by 40 design pixels, a tenth of them in the sketch.
    expect(logo).toMatchObject({ x: 4, y: 3.2 });
    // The clock ends at the last column, the cards at the last row.
    expect(clock.x + clock.width).toBeCloseTo(156, 1);
    expect(cards.y + cards.height).toBeCloseTo(86.8, 1);
    // A gap of 24 design pixels between the logo and the clock.
    expect(clock.x - (logo.x + logo.width)).toBeCloseTo(2.4, 1);
    // The standings on the right of the cards, on their rows, to the last column.
    expect(cards.x).toBe(logo.x);
    expect(standings.x - (cards.x + cards.width)).toBeCloseTo(2.4, 1);
    expect(standings.x + standings.width).toBeCloseTo(156, 1);
    expect(standings.y).toBe(cards.y);
    expect(standings.height).toBe(cards.height);
  });

  it('shares the room equally, also among rows and columns sized by their content', () => {
    const layout = only({
      wide: grid(
        4,
        [
          { block: 'clock', x: 0, y: 0, w: 1, h: 1 },
          { block: 'clock', x: 3, y: 0, w: 1, h: 1 },
        ],
        { fit_columns: [0] },
      ),
    });
    const [first, last] = layoutSketch(layout).blocks;
    expect(first).toMatchObject({ x: 0, y: 0, width: 40, height: 90 });
    expect(last).toMatchObject({ x: 120, width: 40 });
  });

  it('colours each block by its group in the palette, one it does not know as missing', () => {
    const layout = only({
      wide: grid(4, [
        { block: 'logo', x: 0, y: 0, w: 1, h: 1 },
        { block: 'clock', x: 1, y: 0, w: 1, h: 1 },
        { block: 'club.wind', x: 2, y: 0, w: 1, h: 1 },
        { block: 'nothing', x: 3, y: 0, w: 1, h: 1 },
      ]),
    });
    expect(layoutSketch(layout).blocks.map((block) => block.tone)).toEqual([
      'design',
      'race',
      'missing',
      'missing',
    ]);
    const entryOf = (type: string) => (type === 'club.wind' ? { group: 'plugin' as const } : null);
    expect(layoutSketch(layout, 'wide', entryOf).blocks.map((block) => block.tone)).toEqual([
      'missing',
      'missing',
      'plugin',
      'missing',
    ]);
  });

  it('keeps the order of the blocks, the later drawn over the earlier', () => {
    const layout = only({
      wide: grid(2, [
        { block: 'lane-cards', x: 0, y: 0, w: 2, h: 1 },
        { block: 'logo', x: 1, y: 0, w: 1, h: 1 },
      ]),
    });
    expect(layoutSketch(layout).blocks.map((block) => block.type)).toEqual(['lane-cards', 'logo']);
  });

  it('draws the other variants upright, their longer side as long', () => {
    expect(layoutSketch(starterLayout(), 'tall')).toMatchObject({
      variant: 'tall',
      width: 90,
      height: 160,
    });
    const phone = layoutSketch(starterLayout(), 'phone');
    expect(phone).toMatchObject({ variant: 'phone', height: 160 });
    expect(phone.width).toBeCloseTo((390 / 844) * 160, 1);
    expect(phone.blocks.map((block) => block.type)).toEqual(['clock', 'lane-cards', 'standings']);
  });

  it('falls back as a screen does where the layout lacks the variant', () => {
    expect(layoutSketch(only({ wide, tall }), 'phone').variant).toBe('tall');
    expect(layoutSketch(only({ wide }), 'phone').variant).toBe('wide');
    expect(layoutSketch(only({ wide }), 'tall')).toMatchObject({ variant: 'wide', width: 160 });
  });

  it('gives no block a negative size when the padding and the gaps take all the room', () => {
    const layout = only({
      wide: grid(24, [{ block: 'clock', x: 0, y: 0, w: 1, h: 1 }], {
        padding: [200, 200],
        gap: 200,
      }),
    });
    const [block] = layoutSketch(layout).blocks;
    expect(block.width).toBe(0);
    expect(block.height).toBeGreaterThanOrEqual(0);
  });
});
