import { describe, expect, it } from 'vitest';
import { blockEntry } from '../views/blockEntries';
import { builtinViewNames } from '../views/viewIds';
import { builtinLayout, layoutToCopy, type BuiltinLayout } from './builtin';
import { presentVariants, starterLayout } from './format';
import { layoutDrawing } from './hosting';
import { layoutProblems, readLayout } from './validate';

const stack: BuiltinLayout = { layout: starterLayout(), arrangement: 'stack', root: 'tv' };

describe('a layout built in', () => {
  it('is copied as a layout of its own without how it is drawn', () => {
    const copy = layoutToCopy(stack);
    expect(copy).toEqual(starterLayout());
    expect(Object.keys(copy)).toEqual(['variants']);
    expect(layoutProblems(copy)).toEqual([]);
  });

  it('is copied as a copy of its own', () => {
    const copy = layoutToCopy(stack) as { variants: { wide: { gap: number } } };
    copy.variants.wide.gap = 0;
    expect(stack.layout.variants.wide.gap).toBe(24);
  });
});

describe('the layout of the TV big screen', () => {
  const tv = builtinLayout('tv')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(tv.layout)).toEqual([]);
    expect(readLayout(tv.layout)).toEqual(tv.layout);
    for (const { variant } of presentVariants(tv.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its three parts in the view's old root", () => {
    expect(tv.arrangement).toBe('stack');
    expect(tv.root).toBe('tv');
    expect(presentVariants(tv.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 900, height: 1600 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(tv, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('tv');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'header',
        'lane-cards',
        'footer',
      ]);
    }
  });

  it("is copied as a grid of the view's own measures: the head and foot their height, the cards the rest", () => {
    const wide = layoutToCopy(tv).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [32, 40], gap: 24 });
    expect(wide.fit_rows).toEqual([0, 11]);
    expect(wide.blocks).toEqual([
      { block: 'header', x: 0, y: 0, w: 12, h: 1 },
      { block: 'lane-cards', x: 0, y: 1, w: 12, h: 10 },
      { block: 'footer', x: 0, y: 11, w: 12, h: 1 },
    ]);
  });
});

describe('the layout of the timing tower', () => {
  const tower = builtinLayout('tower')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(tower.layout)).toEqual([]);
    expect(readLayout(tower.layout)).toEqual(tower.layout);
    for (const { variant } of presentVariants(tower.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its board and the column beside it in the view's old root", () => {
    expect(tower.arrangement).toBe('stack');
    expect(tower.root).toBe('tower');
    expect(presentVariants(tower.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(tower, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('tower');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual(['tower-list', 'tower-side']);
    }
  });

  it("is copied as a grid of the view's own measures: the column beside its width, the board the rest", () => {
    const wide = layoutToCopy(tower).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [28, 28], gap: 24 });
    expect(wide.fit_rows).toEqual([]);
    expect(wide.fit_columns).toEqual([11]);
    expect(wide.blocks).toEqual([
      { block: 'tower-list', x: 0, y: 0, w: 11, h: 12 },
      { block: 'tower-side', x: 11, y: 0, w: 1, h: 12 },
    ]);
  });
});

describe('the layout of the driver cockpit', () => {
  const cockpit = builtinLayout('cockpit')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(cockpit.layout)).toEqual([]);
    expect(readLayout(cockpit.layout)).toEqual(cockpit.layout);
    for (const { variant } of presentVariants(cockpit.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its cards in the view's old root", () => {
    expect(cockpit.arrangement).toBe('stack');
    expect(cockpit.root).toBe('cockpit');
    expect(presentVariants(cockpit.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(cockpit, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('cockpit');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual(['cockpit-cards']);
    }
  });

  it("is copied as a grid of the view's own margin, the cards filling it", () => {
    const wide = layoutToCopy(cockpit).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [18, 18], gap: 0 });
    expect(wide.fit_rows).toEqual([]);
    expect(wide.fit_columns).toEqual([]);
    expect(wide.blocks).toEqual([{ block: 'cockpit-cards', x: 0, y: 0, w: 12, h: 12 }]);
  });
});

describe('the layout of the cockpit in columns', () => {
  const columns = builtinLayout('columns')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(columns.layout)).toEqual([]);
    expect(readLayout(columns.layout)).toEqual(columns.layout);
    for (const { variant } of presentVariants(columns.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its columns and its bar in the view's old root", () => {
    expect(columns.arrangement).toBe('stack');
    expect(columns.root).toBe('columns-view');
    expect(presentVariants(columns.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(columns, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('columns-view');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'cockpit-columns',
        'track-power',
      ]);
    }
  });

  it("is copied as a grid of the view's own margin: the bar its height, the columns the rest", () => {
    const wide = layoutToCopy(columns).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [18, 18], gap: 18 });
    expect(wide.fit_rows).toEqual([11]);
    expect(wide.fit_columns).toEqual([]);
    expect(wide.blocks).toEqual([
      { block: 'cockpit-columns', x: 0, y: 0, w: 12, h: 11 },
      { block: 'track-power', x: 0, y: 11, w: 12, h: 1 },
    ]);
  });
});

describe('the layout of the sports gauges', () => {
  const sport = builtinLayout('sport')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(sport.layout)).toEqual([]);
    expect(readLayout(sport.layout)).toEqual(sport.layout);
    for (const { variant } of presentVariants(sport.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its head and its dials in the view's old root", () => {
    expect(sport.arrangement).toBe('stack');
    expect(sport.root).toBe('sport');
    expect(presentVariants(sport.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(sport, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('sport');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'sport-header',
        'sport-dials',
      ]);
    }
  });

  it("is copied as a grid of the view's measures: the head its height, the dials the rest", () => {
    const wide = layoutToCopy(sport).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [28, 40], gap: 20 });
    expect(wide.fit_rows).toEqual([0]);
    expect(wide.fit_columns).toEqual([]);
    expect(wide.blocks).toEqual([
      { block: 'sport-header', x: 0, y: 0, w: 12, h: 1 },
      { block: 'sport-dials', x: 0, y: 1, w: 12, h: 11 },
    ]);
  });
});

describe('the layout of the chronograph', () => {
  const chrono = builtinLayout('chrono')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(chrono.layout)).toEqual([]);
    expect(readLayout(chrono.layout)).toEqual(chrono.layout);
    for (const { variant } of presentVariants(chrono.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its head and its watches in the view's old root", () => {
    expect(chrono.arrangement).toBe('stack');
    expect(chrono.root).toBe('chrono');
    expect(presentVariants(chrono.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(chrono, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('chrono');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'chrono-header',
        'chrono-watches',
      ]);
    }
  });

  it("is copied as a grid of the view's measures: the head its height, the watches the rest", () => {
    const wide = layoutToCopy(chrono).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [24, 40], gap: 16 });
    expect(wide.fit_rows).toEqual([0]);
    expect(wide.fit_columns).toEqual([]);
    expect(wide.blocks).toEqual([
      { block: 'chrono-header', x: 0, y: 0, w: 12, h: 1 },
      { block: 'chrono-watches', x: 0, y: 1, w: 12, h: 11 },
    ]);
  });
});

describe('the layout of the vintage board', () => {
  const vintage = builtinLayout('vintage')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(vintage.layout)).toEqual([]);
    expect(readLayout(vintage.layout)).toEqual(vintage.layout);
    for (const { variant } of presentVariants(vintage.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its board and its race clock in the view's old root", () => {
    expect(vintage.arrangement).toBe('stack');
    // Not `.vintage`, the class of the winner screen in the vintage look.
    expect(vintage.root).toBe('vintage-view');
    expect(presentVariants(vintage.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(vintage, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('vintage-view');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'vintage-board',
        'vintage-clock',
      ]);
    }
  });

  it("is copied as a grid of the view's measures: the race clock its width, the board the rest", () => {
    const wide = layoutToCopy(vintage).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [28, 40], gap: 24 });
    expect(wide.fit_rows).toEqual([]);
    expect(wide.fit_columns).toEqual([11]);
    expect(wide.blocks).toEqual([
      { block: 'vintage-board', x: 0, y: 0, w: 11, h: 12 },
      { block: 'vintage-clock', x: 11, y: 0, w: 1, h: 12 },
    ]);
  });
});

describe('the layout of the lane boards', () => {
  const boards = builtinLayout('boards')!;

  it('is a layout without problems, of blocks built in, as the service would keep it', () => {
    expect(layoutProblems(boards.layout)).toEqual([]);
    expect(readLayout(boards.layout)).toEqual(boards.layout);
    for (const { variant } of presentVariants(boards.layout)) {
      for (const block of variant.blocks) {
        expect(blockEntry(block.block), block.block).toMatchObject({ kind: 'builtin' });
      }
    }
  });

  it("is drawn as the stack of its head, its boards and its foot in the view's root", () => {
    expect(boards.arrangement).toBe('stack');
    expect(boards.root).toBe('boards-view');
    expect(presentVariants(boards.layout).map(({ name }) => name)).toEqual(['wide']);
    for (const area of [
      { width: 1920, height: 1080 },
      { width: 1080, height: 1920 },
      { width: 390, height: 844 },
    ]) {
      const drawing = layoutDrawing(boards, area);
      expect(drawing.arrangement).toBe('stack');
      expect(drawing.root).toBe('boards-view');
      expect(drawing.cells.map((cell) => cell.block.block)).toEqual([
        'boards-header',
        'lane-boards',
        'boards-footer',
      ]);
    }
  });

  it("is copied as a grid of the view's measures: the head and the foot their height, the boards the rest", () => {
    const wide = layoutToCopy(boards).variants.wide;
    expect(wide).toMatchObject({ columns: 12, rows: 12, padding: [15, 15], gap: 12 });
    expect(wide.fit_rows).toEqual([0, 11]);
    expect(wide.fit_columns).toEqual([]);
    expect(wide.blocks).toEqual([
      { block: 'boards-header', x: 0, y: 0, w: 12, h: 1 },
      { block: 'lane-boards', x: 0, y: 1, w: 12, h: 10 },
      { block: 'boards-footer', x: 0, y: 11, w: 12, h: 1 },
    ]);
  });
});

describe('the views built in', () => {
  it('are made of blocks: all eight views of a grid, from the TV big screen to the lane boards', () => {
    const made = builtinViewNames.filter((name) => builtinLayout(name) !== null);
    expect(made).toEqual([
      'tv',
      'tower',
      'cockpit',
      'columns',
      'sport',
      'chrono',
      'vintage',
      'boards',
    ]);
  });
});

describe('a layout of a package', () => {
  it('has no arrangement: a package may not say how it is drawn', () => {
    for (const key of ['arrangement', 'root']) {
      const sample = { ...starterLayout(), [key]: key === 'root' ? 'tv' : 'stack' };
      expect(layoutProblems(sample)).toEqual([
        expect.objectContaining({ reason: 'unknown_value', field: `layout.${key}` }),
      ]);
      expect(readLayout(sample)).toBeNull();
    }
    expect('arrangement' in readLayout(starterLayout())!).toBe(false);
  });
});
