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
    ) as { layout: unknown }
  ).layout,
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
            ].includes(key),
        )
        .sort(),
    );
  });

  it("has race control's commands in a block of its own when it has a block of commands", () => {
    expect(layoutCapabilities(only({ wide: withBlock('clock') }), lookup).controls).toBe('overlay');
    expect(layoutCapabilities(only({ wide: withBlock('chaos-button') }), lookup).controls).toBe(
      'block',
    );
    expect(
      layoutCapabilities(only({ wide, phone: withBlock('race-control', phone!) }), lookup).controls,
    ).toBe('block');
  });

  it('shows the ghost when it has a block of the ghost, in any variant', () => {
    expect(layoutCapabilities(only({ wide }), lookup).ghost).toBe(false);
    expect(layoutCapabilities(only({ wide, tall: withBlock('ghost', tall!) }), lookup).ghost).toBe(
      true,
    );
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
  });
});
