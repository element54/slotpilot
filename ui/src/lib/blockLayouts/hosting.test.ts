import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Role } from '../api';
import type { ViewHandle } from '../views/viewApi';
import type { BuiltinBlockApi } from '../views/viewContext.svelte';
import type { BuiltinLayout } from './builtin';
import { starterLayout, type LayoutFile, type Variant } from './format';
import { BlockHosting, blockImage, layoutDrawing, blockHint, type BlockModuleOf } from './hosting';
import { cellStyle, gridStyle } from './render';

/** A grid of `blocks`, every other value as `readLayout` gives it. */
const grid = (blocks: Variant['blocks'], columns = 12, rows = 12): Variant => ({
  columns,
  rows,
  fit_rows: [],
  fit_columns: [],
  padding: [0, 0],
  gap: 0,
  blocks,
});

/** The TV big screen as a stack of its three parts in its old root. */
const tv: BuiltinLayout = {
  layout: {
    variants: {
      wide: grid(
        [
          { block: 'header', x: 0, y: 0, w: 12, h: 1 },
          { block: 'lane-cards', x: 0, y: 1, w: 12, h: 10 },
          { block: 'footer', x: 0, y: 11, w: 12, h: 1 },
        ],
        12,
        12,
      ),
    },
  },
  arrangement: 'stack',
  root: 'tv',
};

const wide = { width: 1600, height: 900 };
const tall = { width: 900, height: 1600 };
const phone = { width: 390, height: 844 };

describe('drawing a layout', () => {
  it("draws a package's layout as a grid of cells, one per block, in their order", () => {
    const layout = starterLayout();
    const drawing = layoutDrawing(layout, wide);
    const variant = layout.variants.wide;
    expect(drawing.variant).toBe('wide');
    expect(drawing.arrangement).toBe('grid');
    expect(drawing.root).toBeNull();
    expect(drawing.style).toBe(gridStyle('wide', variant));
    expect(drawing.cells.map((cell) => cell.block)).toEqual(variant.blocks);
    expect(drawing.cells.map((cell) => cell.style)).toEqual(variant.blocks.map(cellStyle));
  });

  it('gives each cell a key of its own', () => {
    const keys = layoutDrawing(starterLayout(), wide).cells.map((cell) => cell.key);
    expect(new Set(keys).size).toBe(keys.length);
    // The same block twice is two cells.
    const twice: LayoutFile = {
      variants: {
        wide: grid([
          { block: 'clock', x: 0, y: 0, w: 1, h: 1 },
          { block: 'clock', x: 0, y: 0, w: 1, h: 1 },
        ]),
      },
    };
    const [first, second] = layoutDrawing(twice, wide).cells;
    expect(first.key).not.toBe(second.key);
  });

  it('keeps the keys of the cells while the screen changes its size, not its variant', () => {
    const keys = (area: { width: number; height: number }) =>
      layoutDrawing(starterLayout(), area).cells.map((cell) => cell.key);
    expect(keys({ width: 1280, height: 720 })).toEqual(keys(wide));
    expect(keys({ width: 800, height: 1200 })).toEqual(keys(tall));
  });

  it('gives other cells when the variant changes, so each block is mounted anew', () => {
    const layout = starterLayout();
    const byVariant = [wide, tall, phone].map((area) => layoutDrawing(layout, area));
    expect(byVariant.map((drawing) => drawing.variant)).toEqual(['wide', 'tall', 'phone']);
    const [onWide, onTall, onPhone] = byVariant.map(
      (drawing) => new Set(drawing.cells.map((cell) => cell.key)),
    );
    for (const key of onTall) {
      expect(onWide.has(key), key).toBe(false);
      expect(onPhone.has(key), key).toBe(false);
    }
    expect(byVariant[2].cells.map((cell) => cell.block)).toEqual(layout.variants.phone?.blocks);
  });

  it('gives the CSS pixels of a design pixel for the size of reference of the variant', () => {
    const layout = starterLayout();
    expect(layoutDrawing(layout, wide).unit).toBe(1);
    expect(layoutDrawing(layout, { width: 800, height: 600 }).unit).toBe(0.5);
    expect(layoutDrawing(layout, { width: 3200, height: 900 }).unit).toBe(1);
    expect(layoutDrawing(layout, { width: 900, height: 2000 }).unit).toBe(1);
    expect(layoutDrawing(layout, { width: 700, height: 800 }).unit).toBe(0.5);
    expect(layoutDrawing(layout, { width: 390, height: 844 }).unit).toBe(1);
  });

  it('draws a layout built in as a stack in its root, without a grid', () => {
    const drawing = layoutDrawing(tv, { width: 1280, height: 720 });
    expect(drawing.arrangement).toBe('stack');
    expect(drawing.root).toBe('tv');
    expect(drawing.style).toBe('');
    expect(drawing.unit).toBe(0.8);
    expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
      'header',
      'lane-cards',
      'footer',
    ]);
    expect(drawing.cells.every((cell) => cell.style === '')).toBe(true);
  });

  it('draws a layout built in as a grid when it is marked so', () => {
    const drawing = layoutDrawing({ layout: tv.layout, arrangement: 'grid' }, wide);
    expect(drawing.arrangement).toBe('grid');
    expect(drawing.root).toBeNull();
    expect(drawing.style).toBe(gridStyle('wide', tv.layout.variants.wide));
    expect(drawing.cells.map((cell) => cell.style)).toEqual(
      tv.layout.variants.wide.blocks.map(cellStyle),
    );
  });

  it('never draws a stack and a grid under the same keys', () => {
    const stack = layoutDrawing(tv, wide).cells.map((cell) => cell.key);
    const asGrid = layoutDrawing({ layout: tv.layout, arrangement: 'grid' }, wide).cells.map(
      (cell) => cell.key,
    );
    for (const key of stack) expect(asGrid).not.toContain(key);
  });

  it("takes a package's layout as a grid, whatever it names besides its variants", () => {
    const marked = { ...starterLayout(), arrangement: 'stack', root: 'tv' } as LayoutFile;
    const drawing = layoutDrawing(marked, wide);
    expect(drawing.arrangement).toBe('grid');
    expect(drawing.root).toBeNull();
  });
});

/** A target element as far as the hosting touches it. */
function fakeTarget() {
  return { replaceChildren: vi.fn() } as unknown as HTMLElement & {
    replaceChildren: ReturnType<typeof vi.fn>;
  };
}

/** A block module that records its calls in `calls`. */
function fakeBlock(name: string, calls: string[], fail: { mount?: boolean } = {}): BlockModuleOf {
  return {
    mount(_target: HTMLElement, _block: BuiltinBlockApi): ViewHandle {
      calls.push(`mount ${name}`);
      if (fail.mount) throw new Error(`${name} cannot mount`);
      return { unmount: () => void calls.push(`unmount ${name}`) };
    },
  };
}

const block = {} as BuiltinBlockApi;

describe('hosting a block in its field', () => {
  afterEach(() => vi.restoreAllMocks());

  it('mounts a block in its own field with its interface, and unmounts it', () => {
    const calls: string[] = [];
    const target = fakeTarget();
    const mount = vi.fn(() => ({ unmount: () => void calls.push('unmount') }));
    const host = new BlockHosting(target);
    host.show({ mount }, block);
    expect(mount).toHaveBeenCalledWith(target, block);
    expect(host.state).toBe('mounted');
    host.clear();
    expect(calls).toEqual(['unmount']);
    expect(host.state).toBe('empty');
  });

  it('mounts and unmounts each cell on its own', () => {
    const calls: string[] = [];
    const clock = new BlockHosting(fakeTarget());
    const cards = new BlockHosting(fakeTarget());
    clock.show(fakeBlock('clock', calls), block);
    cards.show(fakeBlock('cards', calls), block);
    clock.clear();
    expect(calls).toEqual(['mount clock', 'mount cards', 'unmount clock']);
    expect(clock.state).toBe('empty');
    expect(cards.state).toBe('mounted');
  });

  it('unmounts the block shown before it mounts another in the same field', () => {
    const calls: string[] = [];
    const host = new BlockHosting(fakeTarget());
    host.show(fakeBlock('clock', calls), block);
    host.show(fakeBlock('laps', calls), block);
    expect(calls).toEqual(['mount clock', 'unmount clock', 'mount laps']);
  });

  it('leaves the field empty when a block fails to mount', () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const calls: string[] = [];
    const target = fakeTarget();
    const states: string[] = [];
    const host = new BlockHosting(target, (state) => states.push(state));
    host.show(fakeBlock('broken', calls, { mount: true }), block);
    expect(host.state).toBe('failed');
    expect(target.replaceChildren).toHaveBeenCalledWith();
    expect(states).toEqual(['failed']);
    expect(console.error).toHaveBeenCalledWith('A block failed to mount:', expect.any(Error));
  });

  it('leaves the field empty for a block there is none of, and says it is missing', () => {
    const calls: string[] = [];
    const states: string[] = [];
    const target = fakeTarget();
    const host = new BlockHosting(target, (state) => states.push(state));
    host.show(fakeBlock('clock', calls), block);
    host.show(null, block);
    expect(calls).toEqual(['mount clock', 'unmount clock']);
    expect(host.state).toBe('missing');
    expect(states).toEqual(['mounted', 'empty', 'missing']);
    host.show(fakeBlock('clock', calls), block);
    expect(host.state).toBe('mounted');
    host.clear();
    expect(host.state).toBe('empty');
  });
});

describe('the hint at a block that is missing or failed', () => {
  const logins: (Role | null)[] = [null, 'race_control', 'admin'];

  it('shows only to an administrator logged in, for a block missing or failed', () => {
    for (const login of logins) {
      const admin = login === 'admin';
      expect(blockHint('missing', login, false), String(login)).toBe(admin ? 'missing' : null);
      expect(blockHint('failed', login, false), String(login)).toBe(admin ? 'failed' : null);
    }
    for (const state of ['empty', 'mounted'] as const) {
      expect(blockHint(state, 'admin', false), state).toBeNull();
    }
  });

  it('never shows in a preview, where the editor marks the block', () => {
    for (const login of logins) {
      expect(blockHint('missing', login, true)).toBeNull();
      expect(blockHint('failed', login, true)).toBeNull();
    }
  });
});

describe('the image of a block', () => {
  const files = { 'images/club.svg': '/api/extensions/club/files/images/club.svg?v=1' };

  it("is served where the layout's package serves it", () => {
    const logo = { block: 'logo', x: 0, y: 0, w: 2, h: 1, image: 'images/club.svg' };
    expect(blockImage(logo, files)).toBe(files['images/club.svg']);
  });

  it('is none for a block without one, or one the package does not serve', () => {
    expect(blockImage({ block: 'logo', x: 0, y: 0, w: 2, h: 1 }, files)).toBeNull();
    const gone = { block: 'image', x: 0, y: 0, w: 2, h: 1, image: 'images/gone.png' };
    expect(blockImage(gone, files)).toBeNull();
    expect(blockImage(gone, {})).toBeNull();
    const odd = { block: 'image', x: 0, y: 0, w: 2, h: 1, image: 'toString' };
    expect(blockImage(odd, {})).toBeNull();
  });
});
