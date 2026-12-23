/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { BlockEntry } from '../views/blockEntries';
import { viewEntry } from '../views/directory';
import { builtinViewId } from '../views/viewIds';
import type { LayoutFile, PlacedBlock, Variant } from './format';
import { starterLayout } from './format';
import { cellStyle, gridStyle, layoutCapabilities, variantFor } from './render';
import { readLayout } from './validate';

const example = readLayout(
  (
    JSON.parse(
      readFileSync(
        new URL('../../../../schemas/examples/extension.v1.layout.json', import.meta.url),
        'utf8',
      ),
    ) as { layouts: Record<string, unknown>[] }
  ).layouts.map(({ id: _id, name: _name, ...layout }) => layout)[0],
)!;

const { wide, tall, phone } = starterLayout().variants;
const only = (variants: LayoutFile['variants']): LayoutFile => ({ variants });

describe('the variant a screen shows', () => {
  const nameFor = (width: number, height: number, layout = starterLayout()) =>
    variantFor({ width, height }, layout).name;

  it('is wide when the screen is at least as wide as high', () => {
    expect(nameFor(1600, 900)).toBe('wide');
    expect(nameFor(900, 900)).toBe('wide');
    expect(nameFor(390, 390)).toBe('wide');
  });

  it('is tall when higher, and phone when also narrower than 600 pixels', () => {
    expect(nameFor(900, 1600)).toBe('tall');
    expect(nameFor(600, 601)).toBe('tall');
    expect(nameFor(599, 900)).toBe('phone');
    expect(nameFor(390, 844)).toBe('phone');
  });

  it('falls back to tall, then to wide, where the layout has no such variant', () => {
    expect(nameFor(390, 844, only({ wide, tall }))).toBe('tall');
    expect(nameFor(390, 844, only({ wide }))).toBe('wide');
    expect(nameFor(900, 1600, only({ wide }))).toBe('wide');
    expect(nameFor(900, 1600, only({ wide, phone }))).toBe('wide');
  });

  it('comes with the variant itself', () => {
    const layout = starterLayout();
    expect(variantFor({ width: 390, height: 844 }, layout).variant).toBe(layout.variants.phone);
    expect(variantFor({ width: 1600, height: 900 }, layout).variant).toBe(layout.variants.wide);
  });
});

describe('the style of a grid', () => {
  const declarations = (style: string) =>
    style
      .split(';')
      .map((part) => part.trim())
      .filter((part) => part !== '');

  it('scales a design pixel of the variant to the screen and draws the grid', () => {
    expect(declarations(gridStyle('wide', example.variants.wide))).toEqual([
      '--v: min(100vw / 1600, 100vh / 900)',
      'display: grid',
      `grid-template-columns: ${Array(12).fill('minmax(0, 1fr)').join(' ')}`,
      `grid-template-rows: auto ${Array(10).fill('minmax(0, 1fr)').join(' ')} auto`,
      'padding: calc(32 * var(--v)) calc(40 * var(--v))',
      'gap: calc(24 * var(--v))',
    ]);
  });

  it('takes the size of each variant and sizes its columns to their content too', () => {
    const style = declarations(gridStyle('phone', example.variants.phone!));
    expect(style).toContain('--v: min(100vw / 390, 100vh / 844)');
    expect(style).toContain('grid-template-columns: auto');
    expect(style).toContain(`grid-template-rows: ${Array(4).fill('minmax(0, 1fr)').join(' ')}`);
    expect(style).toContain('padding: 0 0');
    expect(style).toContain('gap: 0');
    expect(declarations(gridStyle('tall', example.variants.tall!))).toContain(
      '--v: min(100vw / 900, 100vh / 1600)',
    );
  });
});

describe('the style of a cell', () => {
  it('places a block on its columns and rows, counted from 1 in CSS', () => {
    const block: PlacedBlock = { block: 'image', x: 9, y: 11, w: 3, h: 1 };
    expect(cellStyle(block)).toBe('grid-column: 10 / span 3; grid-row: 12 / span 1');
    expect(cellStyle({ block: 'clock', x: 0, y: 0, w: 12, h: 12 })).toBe(
      'grid-column: 1 / span 12; grid-row: 1 / span 12',
    );
  });
});

describe('what a layout can do', () => {
  const tv = viewEntry(builtinViewId('tv'))!;

  /** A block entry with the commands given. */
  const entry = (type: string, commands: BlockEntry['commands']) =>
    ({ type, commands }) as BlockEntry;
  const entries: Record<string, BlockEntry> = {
    'chaos-button': entry('chaos-button', 'chaos'),
    'race-control': entry('race-control', 'race_control'),
    phone: entry('phone', 'race_control'),
    clock: entry('clock', 'none'),
  };
  const lookup = (type: string) => entries[type] ?? null;

  const withBlock = (block: string, at: Variant = wide) =>
    ({ ...at, blocks: [...at.blocks, { block, x: 0, y: 0, w: 1, h: 1 }] }) as Variant;

  it('is what the TV big screen can do', () => {
    const capabilities = layoutCapabilities(starterLayout(), lookup);
    for (const [key, value] of Object.entries(capabilities)) {
      expect(value, key).toEqual(tv[key as keyof typeof tv]);
    }
    expect(Object.keys(capabilities).sort()).toEqual(
      Object.keys(tv)
        .filter(
          (key) =>
            ![
              'id',
              'aliases',
              'kind',
              'names',
              'group',
              'icon',
              'settings',
              'layout',
              'layoutPackage',
              'pluginView',
            ].includes(key),
        )
        .sort(),
    );
  });

  /** What `layoutCapabilities` says of a layout whose variants have the
   * blocks given, one list per variant (wide, then tall). */
  const withBlocks = (wideBlocks: string[], tallBlocks?: string[]) =>
    layoutCapabilities(
      only({
        wide: wideBlocks.reduce((at, block) => withBlock(block, at), wide),
        ...(tallBlocks && {
          tall: tallBlocks.reduce((at, block) => withBlock(block, at), tall!),
        }),
      }),
      lookup,
    );

  it("has race control's buttons in a block of its own when every variant has that block", () => {
    expect(withBlocks(['clock']).controls).toBe('overlay');
    expect(withBlocks(['race-control']).controls).toBe('block');
    expect(withBlocks(['race-control'], ['race-control']).controls).toBe('block');
    // A variant without it would have none: they lie over the layout.
    expect(withBlocks([], ['race-control']).controls).toBe('overlay');
    // Before the phone's and the chaos button's.
    expect(withBlocks(['race-control', 'phone', 'chaos-button']).controls).toBe('block');
  });

  it('is the phone when every variant has the phone: its buttons, its lanes picked', () => {
    const phoneLike = withBlocks(['phone'], ['phone', 'clock']);
    expect(phoneLike).toMatchObject({
      controls: 'phone',
      laneChoice: 'pick',
      lostConnection: 'during_run',
      ghost: true,
    });
    expect(withBlocks(['phone', 'chaos-button']).controls).toBe('phone');
    const some = withBlocks(['phone'], ['clock']);
    expect(some).toMatchObject({ controls: 'overlay', laneChoice: 'link', lostConnection: 'none' });
  });

  it('is the chaos button when every variant has it, with no other block of commands', () => {
    expect(withBlocks(['chaos-button'], ['chaos-button'])).toMatchObject({
      controls: 'chaos',
      lostConnection: 'always',
      laneChoice: 'link',
    });
    expect(withBlocks(['chaos-button'], ['clock'])).toMatchObject({
      controls: 'overlay',
      lostConnection: 'none',
    });
    expect(withBlocks(['chaos-button', 'phone'])).toMatchObject({ lostConnection: 'always' });
  });

  it("is never covered by the frame's screens when a variant has the chaos button", () => {
    // As the chaos view: no winner, heat or slide show over the button.
    expect(withBlocks(['clock'])).toMatchObject({ covered: true, slideshow: true });
    expect(withBlocks(['chaos-button'], ['chaos-button'])).toMatchObject({
      covered: false,
      slideshow: false,
    });
    expect(withBlocks(['clock'], ['chaos-button'])).toMatchObject({
      covered: false,
      slideshow: false,
    });
    expect(withBlocks(['race-control', 'chaos-button']).covered).toBe(false);
    // A chaos button there is none of counts as no block.
    expect(layoutCapabilities(only({ wide: withBlock('chaos-button') }), () => null).covered).toBe(
      true,
    );
  });

  it("shows the ghost when it has a block of the ghost, the cockpit's cards or columns, the lane boards or the phone, in any variant", () => {
    expect(layoutCapabilities(only({ wide }), lookup).ghost).toBe(false);
    expect(layoutCapabilities(only({ wide, tall: withBlock('ghost', tall!) }), lookup).ghost).toBe(
      true,
    );
    expect(withBlocks(['clock'], ['cockpit-cards']).ghost).toBe(true);
    expect(withBlocks(['clock'], ['cockpit-columns']).ghost).toBe(true);
    expect(withBlocks(['clock'], ['lane-boards']).ghost).toBe(true);
    expect(withBlocks(['track-power']).ghost).toBe(false);
    expect(withBlocks(['clock'], ['phone']).ghost).toBe(true);
  });

  it('shows the start lights in its own block only when every variant has that block', () => {
    expect(layoutCapabilities(only({ wide }), lookup).startLights).toBe('frame');
    expect(layoutCapabilities(only({ wide: withBlock('start-lights') }), lookup).startLights).toBe(
      'block',
    );
    const both = only({ wide: withBlock('start-lights'), tall: withBlock('start-lights', tall!) });
    expect(layoutCapabilities(both, lookup).startLights).toBe('block');
    const one = only({ wide: withBlock('start-lights'), tall: tall! });
    expect(layoutCapabilities(one, lookup).startLights).toBe('frame');
  });

  it('takes blocks there are none of as no blocks at all', () => {
    expect(layoutCapabilities(only({ wide: withBlock('club.wind') }), lookup)).toEqual(
      layoutCapabilities(only({ wide }), lookup),
    );
    const none = () => null;
    for (const type of ['race-control', 'phone', 'chaos-button']) {
      expect(layoutCapabilities(only({ wide: withBlock(type) }), none), type).toEqual(
        layoutCapabilities(only({ wide }), none),
      );
    }
  });
});
