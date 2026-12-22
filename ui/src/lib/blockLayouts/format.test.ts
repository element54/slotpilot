/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  IMAGE_BLOCKS,
  MAX_BLOCKS,
  MAX_GRID,
  MAX_SETTINGS,
  MAX_SETTING_TEXT_CHARS,
  MAX_SPACING,
  presentVariants,
  referenceSizes,
  starterLayout,
  variantNames,
} from './format';
import { layoutProblems } from './validate';

// The service's format of layouts, whose limits the UI mirrors.
const rust = readFileSync(
  new URL('../../../../crates/slotpilot-store/src/layout_file.rs', import.meta.url),
  'utf8',
);
const starterFile = JSON.parse(
  readFileSync(
    new URL('../../../../schemas/examples/extension.v1.layout-starter.json', import.meta.url),
    'utf8',
  ),
) as { layouts: Record<string, unknown>[] };

/** The value of the Rust constant `name`. */
function constant(name: string): string {
  const found = new RegExp(`pub const ${name}: [^=]+= ([^;]+);`).exec(rust);
  if (found === null) throw new Error(`no constant ${name} in layout_file.rs`);
  return found[1];
}

describe('the format of layouts', () => {
  it('has the limits of the service', () => {
    expect(String(MAX_GRID)).toBe(constant('MAX_GRID'));
    expect(String(MAX_BLOCKS)).toBe(constant('MAX_BLOCKS'));
    expect(String(MAX_SPACING)).toBe(constant('MAX_SPACING'));
    expect(String(MAX_SETTINGS)).toBe(constant('MAX_SETTINGS'));
    expect(String(MAX_SETTING_TEXT_CHARS)).toBe(constant('MAX_SETTING_TEXT_CHARS'));
    expect(constant('IMAGE_BLOCKS')).toBe(`[${IMAGE_BLOCKS.map((b) => `"${b}"`).join(', ')}]`);
  });

  it('has the variants of the service, each with its size', () => {
    expect(variantNames).toEqual(['wide', 'tall', 'phone']);
    for (const name of variantNames) {
      const Name = name[0].toUpperCase() + name.slice(1);
      const { width, height } = referenceSizes[name];
      expect(rust, name).toContain(`VariantName::${Name} => (${width}, ${height}),`);
      expect(rust, name).toContain(`VariantName::${Name} => "${name}",`);
    }
    expect(referenceSizes.wide).toEqual({ width: 1600, height: 900 });
    expect(referenceSizes.tall).toEqual({ width: 900, height: 1600 });
    expect(referenceSizes.phone).toEqual({ width: 390, height: 844 });
  });
});

describe('the starter layout', () => {
  it('is the example file the service reads too', () => {
    const { id: _id, name: _name, ...layout } = starterFile.layouts[0]!;
    expect(starterLayout()).toEqual(layout);
    expect(rust).toContain('extension.v1.layout-starter.json');
  });

  it('is valid, has every variant and the usual blocks, and no files', () => {
    const starter = starterLayout();
    expect(layoutProblems(starter)).toEqual([]);
    expect(presentVariants(starter).map((entry) => entry.name)).toEqual(variantNames);
    const wide = starter.variants.wide.blocks.map((block) => block.block);
    for (const block of ['logo', 'clock', 'lane-cards']) expect(wide).toContain(block);
    // The standings below the cards where the screen is higher than wide.
    expect(starter.variants.tall?.blocks.map((block) => block.block)).toContain('standings');
    for (const { variant } of presentVariants(starter)) {
      expect(variant.blocks.every((block) => block.image === undefined)).toBe(true);
    }
  });

  it('is a copy of its own each time', () => {
    const first = starterLayout() as { variants: { wide: { gap: number } } };
    first.variants.wide.gap = 0;
    expect(starterLayout().variants.wide.gap).toBe(24);
  });
});

describe('the variants of a layout', () => {
  it('are listed in their order, those left out left out', () => {
    const wide = starterLayout().variants.wide;
    const phone = starterLayout().variants.phone!;
    expect(presentVariants({ variants: { wide } })).toEqual([{ name: 'wide', variant: wide }]);
    expect(presentVariants({ variants: { phone, wide } }).map((entry) => entry.name)).toEqual([
      'wide',
      'phone',
    ]);
  });
});
