import { describe, expect, it, vi } from 'vitest';
import PanelTop from '@lucide/svelte/icons/panel-top';
import example from '../../../schemas/examples/extension.v1.layout.json';
import { ApiError, type LayoutChange, type LayoutDetail, type NewLayout } from './api';
import { MAX_BLOCKS, starterLayout, type LayoutFile, type Variant } from './blockLayouts/format';
import { readLayout } from './blockLayouts/validate';
import type { BuiltinLayout } from './blockLayouts/builtin';
import { translate, type Language, type MessageKey, type Params } from './i18n';
import { withPaths } from './packageFiles';
import type { BlockEntry } from './views/blockEntries';
import {
  EDIT_MIN_WIDTH,
  addBlock,
  addVariant,
  blockFrames,
  blockLabel,
  blockTitle,
  blockValues,
  builtinDraft,
  canAddBlock,
  canEditAt,
  cellAt,
  cellsFrame,
  copyName,
  dragBlock,
  draftFrom,
  draftProblems,
  draftUrls,
  fieldPlace,
  fileSteps,
  fileUrl,
  freeSpot,
  gridForm,
  emptyFits,
  gridOf,
  gridValue,
  layoutChange,
  missingBlocks,
  moveBlock,
  namedPaths,
  newBlock,
  nudgeBlock,
  paletteGroups,
  pickBlock,
  placeForm,
  placeValue,
  previewDetail,
  refusalPlace,
  removeBlock,
  removeVariant,
  replaceBlock,
  saveLayout,
  setBlockImage,
  starterDraft,
  tidyFiles,
  uniformGrid,
  withBlockValues,
  withFit,
  withGridSize,
  withGridValue,
  withPlaceValue,
  withVariant,
  type GridLines,
  type LayoutDraft,
  type PreviewMeasure,
} from './layoutEditor';

const tIn = (language: Language) => (key: MessageKey, params?: Params) =>
  translate(language, key, params);
const t = tIn('en');

const fileAddress = (path: string) => `/api/extensions/club-tv/files/${path}?v=0123abcd`;

const { id: _id, name: _name, ...exampleLayout } = example.layouts[0]!;

/** The layout of the example package `club-tv` as
 * `GET /api/layouts/club-tv/layout` gives it: two images, a block of a
 * plugin. */
function clubTv(): LayoutDetail {
  return {
    id: 'club-tv/layout',
    name: 'Club TV',
    version: '1.0.0',
    enabled: true,
    own: true,
    layout: readLayout(exampleLayout) as unknown as LayoutDetail['layout'],
    files: {
      'images/sponsor.png': fileAddress('images/sponsor.png'),
      'images/club.svg': fileAddress('images/club.svg'),
    },
    other_files: [],
  };
}

const wide = (layout: LayoutFile): Variant => layout.variants.wide;

/** A block of the palette, as the directory of the blocks has them. */
function entry(type: string, change: Partial<BlockEntry> = {}): BlockEntry {
  return {
    type,
    kind: 'builtin',
    names: { title: { text: { en: `The ${type}`, de: `Der ${type}` } }, note: { text: '' } },
    group: 'race',
    icon: PanelTop,
    settings: [],
    size: { min: [1, 1], preferred: [4, 2] },
    lanes: false,
    commands: 'none',
    ...change,
  };
}

/** A grid of `columns` × `rows` empty, at 0, 0 with no padding or gap. */
function plain(columns = 12, rows = 12, blocks: Variant['blocks'] = []): Variant {
  return { columns, rows, fit_rows: [], fit_columns: [], padding: [0, 0], gap: 0, blocks };
}

const png = () => new Blob(['png'], { type: 'image/png' });

/** Gives `blob:` addresses one after the other, as the browser would. */
function objectUrls() {
  let count = 0;
  return vi.fn(() => `blob:http://localhost/${++count}`);
}

describe('a draft', () => {
  it('holds the layout, its name and where its images are', () => {
    const draft = draftFrom(clubTv(), 'Club TV (copy)');
    expect(draft.name).toBe('Club TV (copy)');
    expect(wide(draft.layout).blocks).toHaveLength(4);
    expect(draft.saved['images/club.svg']).toBe(fileAddress('images/club.svg'));
    expect(draft.added).toEqual({});
    // A copy: changing the draft leaves the detail as it was.
    const detail = clubTv();
    const own = draftFrom(detail, 'x');
    (own.layout.variants.wide.blocks as unknown[]).pop();
    expect(detail.layout.variants.wide.blocks).toHaveLength(4);
  });

  it('starts on the starter layout, or on a view built in', () => {
    const draft = starterDraft('Club');
    expect(draft).toEqual({ name: 'Club', layout: starterLayout(), saved: {}, added: {} });
    const builtin: BuiltinLayout = { layout: starterLayout(), arrangement: 'stack', root: 'tv' };
    const copy = builtinDraft(builtin, 'TV (copy)');
    expect(copy.layout).toEqual(starterLayout());
    expect(copy.layout).not.toHaveProperty('arrangement');
    expect(copy.layout.variants).not.toBe(builtin.layout.variants);
  });

  it('sends the trimmed name and the whole layout', () => {
    const draft = { ...draftFrom(clubTv(), '  Club TV '), layout: starterLayout() };
    expect(layoutChange(draft)).toEqual({ name: 'Club TV', layout: starterLayout() });
  });

  it('names a copy', () => {
    expect(copyName(t, 'Club TV')).toBe('Club TV (copy)');
    expect(copyName(tIn('de'), 'Club TV')).toBe('Club TV (Kopie)');
  });

  it('is edited only on a screen wide enough', () => {
    expect(EDIT_MIN_WIDTH).toBe(900);
    expect(canEditAt(899)).toBe(false);
    expect(canEditAt(900)).toBe(true);
  });
});

describe('images of a draft', () => {
  it('lists the images the blocks of every variant name, each once', () => {
    const layout = draftFrom(clubTv(), 'x').layout;
    expect(namedPaths(layout)).toEqual(['images/sponsor.png', 'images/club.svg']);
    const twice = withVariant(layout, 'phone', { ...wide(layout) });
    expect(namedPaths(twice)).toEqual(['images/sponsor.png', 'images/club.svg']);
  });

  it('puts an image chosen at a path of its own, which a saved one never has', () => {
    const objectUrl = objectUrls();
    let draft = draftFrom(clubTv(), 'x');
    draft = setBlockImage(draft, 'wide', 2, new File(['x'], 'Sponsor.PNG'), objectUrl);
    expect(wide(draft.layout).blocks[2].image).toBe('images/sponsor-2.png');
    expect(fileUrl(draft, 'images/sponsor-2.png')).toBe('blob:http://localhost/1');
    expect(fileUrl(draft, 'images/club.svg')).toBe(fileAddress('images/club.svg'));
    expect(fileUrl(draft, 'images/none.png')).toBeNull();
    // Without a name, by its type and the block's type.
    draft = setBlockImage(draft, 'tall', 2, png(), objectUrl);
    expect(draft.layout.variants.tall?.blocks[2].image).toBe('images/logo.png');
    expect(draftUrls(draft)).toEqual(['blob:http://localhost/1', 'blob:http://localhost/2']);
  });

  it('takes no image for a block that shows none, nor a file that is no image', () => {
    const draft = draftFrom(clubTv(), 'x');
    expect(setBlockImage(draft, 'wide', 0, png(), objectUrls())).toBe(draft);
    const text = new Blob(['x'], { type: 'text/plain' });
    expect(setBlockImage(draft, 'wide', 2, text, objectUrls())).toBe(draft);
    expect(setBlockImage(draft, 'phone', 7, png(), objectUrls())).toBe(draft);
  });

  it('removes the image of a block', () => {
    const draft = setBlockImage(draftFrom(clubTv(), 'x'), 'wide', 2, null);
    expect(wide(draft.layout).blocks[2]).not.toHaveProperty('image');
    expect(wide(draft.layout).blocks[2].settings).toEqual({ fit: 'contain' });
  });

  it('drops the images chosen that no block names any more', () => {
    const objectUrl = objectUrls();
    let draft = setBlockImage(draftFrom(clubTv(), 'x'), 'wide', 2, png(), objectUrl);
    draft = setBlockImage(draft, 'wide', 2, png(), objectUrl);
    const { draft: tidy, released } = tidyFiles(draft);
    expect(released).toEqual(['blob:http://localhost/1']);
    expect(Object.keys(tidy.added)).toEqual(['images/image-2.png']);
    expect(tidyFiles(tidy).draft).toBe(tidy);
  });

  it('gives the preview the draft with its images, while it keeps the rules', () => {
    const draft = setBlockImage(draftFrom(clubTv(), 'Club'), 'wide', 2, png(), objectUrls());
    const detail = previewDetail(draft);
    expect(detail?.id).toBe('draft');
    expect(detail?.name).toBe('Club');
    expect(detail?.files['images/image.png']).toBe('blob:http://localhost/1');
    expect(detail?.files['images/club.svg']).toBe(fileAddress('images/club.svg'));
    expect(detail?.layout).toEqual(draft.layout);
    const bad = withVariant(draft.layout, 'wide', { ...wide(draft.layout), gap: 900 });
    expect(previewDetail({ ...draft, layout: bad })).toBeNull();
  });
});

describe('variants', () => {
  it('adds one as a copy of another, wide if not told', () => {
    const layout: LayoutFile = { variants: { wide: plain(12, 12) } };
    const tall = addVariant(layout, 'tall');
    expect(tall.variants.tall).toEqual(plain(12, 12));
    expect(tall.variants.tall).not.toBe(layout.variants.wide);
    const phone = addVariant(withVariant(tall, 'tall', plain(6, 16)), 'phone', 'tall');
    expect(phone.variants.phone).toEqual(plain(6, 16));
    // From a variant it lacks: from wide.
    expect(addVariant(layout, 'phone', 'tall').variants.phone).toEqual(plain(12, 12));
    // One it has stays.
    expect(addVariant(tall, 'tall', 'wide')).toBe(tall);
  });

  it('removes one, but never wide', () => {
    const layout = starterLayout();
    expect(Object.keys(removeVariant(layout, 'tall').variants)).toEqual(['wide', 'phone']);
    expect(removeVariant(layout, 'wide')).toBe(layout);
  });
});

describe('blocks', () => {
  it('places a new block at its preferred size on the first free cells', () => {
    const variant = plain(12, 12, [{ block: 'clock', x: 0, y: 0, w: 6, h: 2 }]);
    expect(newBlock(entry('laps'), variant)).toEqual({ block: 'laps', x: 6, y: 0, w: 4, h: 2 });
    expect(freeSpot(plain(2, 2, [{ block: 'a', x: 0, y: 0, w: 2, h: 2 }]), 1, 1)).toBeNull();
    // On a full grid, on the top left over the others.
    const full = plain(4, 2, [{ block: 'clock', x: 0, y: 0, w: 4, h: 2 }]);
    expect(newBlock(entry('laps'), full)).toEqual({ block: 'laps', x: 0, y: 0, w: 4, h: 2 });
  });

  it('places a new block where it is dropped, on the grid, and no larger than it', () => {
    expect(newBlock(entry('laps'), plain(), { x: 3, y: 5 })).toMatchObject({ x: 3, y: 5 });
    expect(newBlock(entry('laps'), plain(), { x: 11, y: 11 })).toMatchObject({ x: 8, y: 10 });
    const big = entry('lane-cards', { size: { min: [3, 3], preferred: [12, 10] } });
    expect(newBlock(big, plain(6, 4))).toEqual({ block: 'lane-cards', x: 0, y: 0, w: 6, h: 4 });
  });

  it('adds blocks on top, up to the most a variant has', () => {
    const block = { block: 'clock', x: 0, y: 0, w: 1, h: 1 };
    const variant = addBlock(plain(), block);
    expect(variant.blocks).toEqual([block]);
    const full = plain(
      12,
      12,
      Array.from({ length: MAX_BLOCKS }, () => block),
    );
    expect(canAddBlock(full)).toBe(false);
    expect(addBlock(full, block)).toBe(full);
  });

  it('replaces, removes and orders blocks', () => {
    const [a, b, c] = ['a', 'b', 'c'].map((block) => ({ block, x: 0, y: 0, w: 1, h: 1 }));
    const variant = plain(12, 12, [a, b, c]);
    expect(replaceBlock(variant, 1, c).blocks).toEqual([a, c, c]);
    expect(removeBlock(variant, 0).blocks).toEqual([b, c]);
    expect(moveBlock(variant, 0, 2).blocks).toEqual([b, c, a]);
    expect(moveBlock(variant, 2, 0).blocks).toEqual([c, a, b]);
    expect(moveBlock(variant, 0, 3)).toBe(variant);
  });

  it('finds the blocks there is none of, which the editor marks', () => {
    const variant = wide(draftFrom(clubTv(), 'x').layout);
    const known = (type: string) => (type === 'header' ? entry(type) : null);
    expect(missingBlocks(variant, known)).toEqual([1, 2, 3]);
  });

  it('names a block by its title, a missing one by its type', () => {
    const known = (type: string) => (type === 'clock' ? entry(type) : null);
    const clock = { block: 'clock', x: 2, y: 0, w: 4, h: 2 };
    expect(blockTitle(clock, t, 'en', known)).toBe('The clock');
    expect(blockTitle(clock, tIn('de'), 'de', known)).toBe('Der clock');
    expect(blockTitle({ ...clock, block: 'club.wind' }, t, 'en', known)).toBe(
      'Block missing: club.wind',
    );
    expect(blockLabel(clock, t, 'en', known)).toBe('The clock: column 3, row 1, 4 × 2 cells');
    expect(blockLabel({ ...clock, w: 1, h: 1 }, tIn('de'), 'de', known)).toBe(
      'Der clock: Spalte 3, Zeile 1, 1 × 1 Zellen',
    );
  });

  it('groups the palette in its order, without empty groups', () => {
    const groups = paletteGroups([
      entry('logo', { group: 'design' }),
      entry('clock'),
      entry('laps', { group: 'times' }),
      entry('club.wind', { group: 'plugin', kind: 'plugin', plugin: 'club' }),
    ]);
    expect(groups.map(({ group, entries }) => [group, entries.map((each) => each.type)])).toEqual([
      ['race', ['clock']],
      ['times', ['laps']],
      ['design', ['logo']],
      ['plugin', ['club.wind']],
    ]);
  });
});

describe('the settings of a block', () => {
  const clock = entry('clock', {
    settings: [
      { type: 'switch', key: 'seconds', label: 'Seconds', default: true },
      { type: 'choice', key: 'size', label: 'Size', options: [], default: 'large' },
      { type: 'text', key: 'title', label: 'Title' },
      { type: 'number', key: 'digits', label: 'Digits', min: 0, max: 3 },
    ],
  });

  it('gives the form the values the layout has, the defaults for the rest', () => {
    const block = { block: 'clock', x: 0, y: 0, w: 1, h: 1, settings: { seconds: false } };
    expect(blockValues(block, clock)).toEqual({
      seconds: false,
      size: 'large',
      title: '',
      digits: null,
    });
    expect(blockValues(block, null)).toEqual({});
  });

  it('writes only what differs from the default, and keeps settings it does not know', () => {
    const block = {
      block: 'clock',
      x: 0,
      y: 0,
      w: 1,
      h: 1,
      settings: { seconds: false, later: 'kept' },
    };
    const changed = withBlockValues(block, clock, {
      seconds: true,
      size: 'small',
      title: 'Race',
      digits: 2,
    });
    expect(changed.settings).toEqual({ digits: 2, later: 'kept', size: 'small', title: 'Race' });
    const back = withBlockValues({ ...block, settings: { seconds: false } }, clock, {
      seconds: true,
      size: 'large',
      title: '',
      digits: null,
    });
    expect(back).not.toHaveProperty('settings');
    // A block there is none of keeps what it has.
    expect(withBlockValues(block, null, { seconds: true })).toBe(block);
  });
});

describe('the grid', () => {
  it('changes its size and keeps every block on it', () => {
    const variant: Variant = {
      ...plain(12, 12, [
        { block: 'a', x: 8, y: 0, w: 4, h: 12 },
        { block: 'b', x: 0, y: 10, w: 12, h: 2 },
      ]),
      fit_rows: [0, 11],
      fit_columns: [9],
    };
    const small = withGridSize(variant, 6, 8);
    expect(small.columns).toBe(6);
    expect(small.rows).toBe(8);
    expect(small.blocks).toEqual([
      { block: 'a', x: 2, y: 0, w: 4, h: 8 },
      { block: 'b', x: 0, y: 6, w: 6, h: 2 },
    ]);
    expect(small.fit_rows).toEqual([0]);
    expect(small.fit_columns).toEqual([]);
    expect(withGridSize(variant, 30, 0)).toMatchObject({ columns: 24, rows: 1 });
  });

  it('makes rows and columns take the size of their content, or not', () => {
    const variant = plain(4, 4);
    const fitted = withFit(withFit(variant, 'rows', 3, true), 'rows', 0, true);
    expect(fitted.fit_rows).toEqual([0, 3]);
    expect(withFit(fitted, 'rows', 3, false).fit_rows).toEqual([0]);
    expect(withFit(fitted, 'rows', 3, true)).toBe(fitted);
    expect(withFit(variant, 'columns', 9, true)).toBe(variant);
    expect(withFit(variant, 'columns', 1, true).fit_columns).toEqual([1]);
  });

  it('has a form of its size and spacing', () => {
    const [group] = gridForm(t);
    expect(group.label).toBe('Grid');
    expect(group.fields.map((field) => [field.key, field.label])).toEqual([
      ['columns', 'Columns'],
      ['rows', 'Rows'],
      ['padding_y', 'Space at the top and bottom'],
      ['padding_x', 'Space at the left and right'],
      ['gap', 'Space between cells'],
    ]);
    expect(group.fields[0]).toMatchObject({ type: 'number', min: 1, max: 24, step: 1 });
    expect(group.fields[4]).toMatchObject({ min: 0, max: 200, unit: 'px' });
    // What the pixels of the spacing are is said once, for the group.
    expect(group.help).toBe(t('layout_editor.help.spacing'));
    expect(group.fields.filter((field) => field.help !== undefined)).toEqual([]);
  });

  it('reads and sets the grid’s values by the form’s keys', () => {
    const variant = wide(draftFrom(clubTv(), 'x').layout);
    expect(
      ['columns', 'rows', 'padding_y', 'padding_x', 'gap'].map((key) =>
        gridValue(variant, key as never),
      ),
    ).toEqual([12, 12, 32, 40, 24]);
    expect(withGridValue(variant, 'padding_x', 10).padding).toEqual([32, 10]);
    expect(withGridValue(variant, 'padding_y', 0).padding).toEqual([0, 40]);
    expect(withGridValue(variant, 'gap', 8).gap).toBe(8);
    // A new size keeps the blocks on the grid.
    expect(withGridValue(variant, 'columns', 6).blocks[2]).toMatchObject({ x: 3, w: 3 });
    // A value against the rules stays as given, so the checks name it.
    expect(withGridValue(variant, 'columns', 30).columns).toBe(30);
    expect(withGridValue(variant, 'gap', null).gap).toBeNull();
  });
});

describe('where a block is in the form', () => {
  const block = { block: 'clock', x: 2, y: 3, w: 4, h: 2 };

  it('counts columns and rows from 1', () => {
    const [group] = placeForm(plain(12, 8), t);
    expect(group.label).toBe('Place');
    expect(group.fields.map((field) => [field.key, field.label, field.type])).toEqual([
      ['x', 'Column', 'number'],
      ['y', 'Row', 'number'],
      ['w', 'Width in columns', 'number'],
      ['h', 'Height in rows', 'number'],
    ]);
    expect(group.fields.map((field) => ('max' in field ? field.max : null))).toEqual([
      12, 8, 12, 8,
    ]);
    expect(['x', 'y', 'w', 'h'].map((key) => placeValue(block, key as never))).toEqual([
      3, 4, 4, 2,
    ]);
    expect(withPlaceValue(block, 'x', 1)).toEqual({ ...block, x: 0 });
    expect(withPlaceValue(block, 'h', 5)).toEqual({ ...block, h: 5 });
    expect(withPlaceValue(block, 'y', null)).toEqual({ ...block, y: null });
  });
});

describe('the grid as the preview draws it', () => {
  // 12 × 12 at 1600 × 900, padding 32 and 40, gap 24: a column is
  // (1600 - 80 - 11 · 24) / 12 = 104.67 wide, a row (900 - 64 - 11 · 24) / 12
  // = 47.67 high.
  const variant = wide(draftFrom(clubTv(), 'x').layout);
  const grid = uniformGrid('wide', variant, { width: 1600, height: 900 });

  it('reckons the tracks of a grid whose tracks share the room equally', () => {
    expect(grid.columns).toHaveLength(12);
    expect(grid.rows).toHaveLength(12);
    expect(grid.columns[0][0]).toBe(40);
    expect(grid.columns[0][1]).toBeCloseTo(144.67, 2);
    expect(grid.columns[1][0]).toBeCloseTo(168.67, 2);
    expect(grid.columns[11][1]).toBeCloseTo(1560, 6);
    expect(grid.rows[0]).toEqual([32, expect.closeTo(79.67, 2)]);
    expect(grid.rows[11][1]).toBeCloseTo(868, 6);
    // Half the size: a design pixel is half a pixel.
    const half = uniformGrid('wide', variant, { width: 800, height: 450 });
    expect(half.columns[0][0]).toBe(20);
    expect(half.columns[11][1]).toBeCloseTo(780, 6);
  });

  it('uses the measured tracks of the variant shown, else the reckoned ones', () => {
    const measure: PreviewMeasure = {
      variant: 'wide',
      columns: grid.columns,
      rows: [[32, 100], ...grid.rows.slice(1)],
      blocks: [],
    };
    expect(gridOf(measure, 'wide', variant, { width: 1600, height: 900 }).rows[0]).toEqual([
      32, 100,
    ]);
    // Measured for another variant: reckoned for the one asked.
    expect(gridOf(measure, 'tall', variant, { width: 1600, height: 900 })).toEqual(
      uniformGrid('tall', variant, { width: 1600, height: 900 }),
    );
    const fewer = { ...measure, columns: grid.columns.slice(1) };
    expect(gridOf(fewer, 'wide', variant, { width: 1600, height: 900 })).toEqual(grid);
    expect(gridOf(null, 'wide', variant, { width: 1600, height: 900 })).toEqual(grid);
  });

  it('gives the frame of the cells a block covers', () => {
    const frame = cellsFrame({ x: 1, y: 0, w: 2, h: 1 }, grid);
    expect(frame.x).toBeCloseTo(168.67, 2);
    expect(frame.width).toBeCloseTo((1256 / 12) * 2 + 24, 6);
    expect(frame.y).toBe(32);
    // Cells past the grid end at its last track.
    expect(cellsFrame({ x: 10, y: 0, w: 5, h: 1 }, grid).x).toBe(grid.columns[10][0]);
    expect(cellsFrame({ x: 10, y: 0, w: 5, h: 1 }, grid).width).toBeCloseTo(
      grid.columns[11][1] - grid.columns[10][0],
      6,
    );
  });

  it('takes the frames the preview reported, else those of the cells', () => {
    const reported = { x: 0, y: 0, width: 10, height: 10 };
    const measure: PreviewMeasure = {
      variant: 'wide',
      columns: grid.columns,
      rows: grid.rows,
      blocks: [reported, null, reported, reported],
    };
    const frames = blockFrames(variant, 'wide', measure, grid);
    expect(frames[0]).toEqual(reported);
    expect(frames[1]).toEqual(cellsFrame(variant.blocks[1], grid));
    // Reported for another variant, or for other blocks: the cells.
    expect(blockFrames(variant, 'tall', measure, grid)[0]).toEqual(
      cellsFrame(variant.blocks[0], grid),
    );
    const fewer = { ...measure, blocks: [reported] };
    expect(blockFrames(variant, 'wide', fewer, grid)[0]).toEqual(
      cellsFrame(variant.blocks[0], grid),
    );
  });

  it('picks a handle of the block selected, else the block drawn last at a point', () => {
    const frames = blockFrames(variant, 'wide', null, grid);
    // The sponsor's image lies over the foot's row; the wind block is last.
    expect(pickBlock(frames, null, { x: 1400, y: 850 }, 8)).toEqual({
      index: 2,
      handle: 'move',
    });
    expect(pickBlock(frames, null, { x: 100, y: 850 }, 8)).toEqual({ index: 3, handle: 'move' });
    expect(pickBlock(frames, 1, { x: 41, y: 104 }, 8)).toEqual({ index: 1, handle: 'nw' });
    expect(pickBlock(frames, null, { x: 5, y: 5 }, 8)).toBeNull();
  });

  it('finds the cell at a point, the nearest outside the grid', () => {
    expect(cellAt({ x: 41, y: 33 }, grid)).toEqual({ x: 0, y: 0 });
    expect(cellAt({ x: 170, y: 110 }, grid)).toEqual({ x: 1, y: 1 });
    // In a gap: the nearer cell.
    expect(cellAt({ x: 146, y: 33 }, grid)).toEqual({ x: 0, y: 0 });
    expect(cellAt({ x: 166, y: 33 }, grid)).toEqual({ x: 1, y: 0 });
    expect(cellAt({ x: -50, y: 2000 }, grid)).toEqual({ x: 0, y: 11 });
  });

  it('names the rows and columns that fit their content but were drawn without size', () => {
    // The starter variant: rows 0 and 11 fit their content.
    const fitted = { ...variant, fit_rows: [0, 11], fit_columns: [2] };
    const measure: PreviewMeasure = {
      variant: 'wide',
      columns: grid.columns.map((span, index) => (index === 2 ? [span[0], span[0]] : span)),
      rows: grid.rows.map((span, index) => (index === 11 ? [span[0], span[0] + 0.4] : span)),
      blocks: [],
    };
    expect(emptyFits(measure, 'wide', fitted)).toEqual({ rows: [11], columns: [2] });
    // A track that does not fit its content may be small.
    expect(emptyFits(measure, 'wide', { ...fitted, fit_rows: [0], fit_columns: [] })).toEqual({
      rows: [],
      columns: [],
    });
    // Not measured, or measured for another variant or grid: nothing known.
    expect(emptyFits(null, 'wide', fitted)).toEqual({ rows: [], columns: [] });
    expect(emptyFits(measure, 'tall', fitted)).toEqual({ rows: [], columns: [] });
    expect(emptyFits(measure, 'wide', { ...fitted, rows: 11, fit_rows: [0] })).toEqual({
      rows: [],
      columns: [],
    });
  });
});

describe('dragging a block on the grid', () => {
  // 10 columns of 100 px and 5 rows of 100 px, no gap.
  const spans = (count: number) =>
    Array.from({ length: count }, (_, index) => [index * 100, index * 100 + 100] as const);
  const grid: GridLines = { columns: spans(10), rows: spans(5) };
  const block = { block: 'clock', x: 2, y: 1, w: 3, h: 2, settings: { seconds: true } };

  it('moves onto the nearest cells and stays on the grid', () => {
    expect(dragBlock(block, 'move', 40, 0, grid)).toEqual(block);
    expect(dragBlock(block, 'move', 60, 149, grid)).toEqual({ ...block, x: 3, y: 2 });
    expect(dragBlock(block, 'move', 2000, -2000, grid)).toEqual({ ...block, x: 7, y: 0 });
  });

  it('resizes at a handle onto the lines of the grid, at least one cell', () => {
    expect(dragBlock(block, 'se', 120, 60, grid)).toEqual({ ...block, w: 4, h: 3 });
    expect(dragBlock(block, 'nw', -160, 0, grid)).toEqual({ ...block, x: 0, w: 5 });
    expect(dragBlock(block, 'e', -900, 0, grid)).toEqual({ ...block, w: 1 });
    expect(dragBlock(block, 'n', 0, 900, grid)).toEqual({ ...block, y: 2, h: 1 });
    expect(dragBlock(block, 's', 0, 900, grid)).toEqual({ ...block, h: 4 });
  });

  it('snaps to tracks of different sizes', () => {
    // A first row of 20 px that fits its content, then rows of 200 px.
    const fitted: GridLines = {
      columns: spans(10),
      rows: [
        [0, 20],
        [20, 220],
        [220, 420],
      ],
    };
    const top = { block: 'header', x: 0, y: 0, w: 10, h: 1 };
    expect(dragBlock(top, 's', 0, 90, fitted)).toEqual({ ...top, h: 1 });
    expect(dragBlock(top, 's', 0, 130, fitted)).toEqual({ ...top, h: 2 });
    expect(dragBlock(top, 'move', 0, 15, fitted)).toEqual({ ...top, y: 1 });
  });

  it('moves a cell per arrow key, and resizes with Shift', () => {
    const variant = plain(10, 5);
    expect(nudgeBlock(block, 'ArrowLeft', false, variant)).toEqual({ ...block, x: 1 });
    expect(nudgeBlock(block, 'ArrowDown', false, variant)).toEqual({ ...block, y: 2 });
    expect(nudgeBlock({ ...block, y: 3 }, 'ArrowDown', false, variant)).toEqual({
      ...block,
      y: 3,
    });
    expect(nudgeBlock(block, 'ArrowRight', true, variant)).toEqual({ ...block, w: 4 });
    expect(nudgeBlock(block, 'ArrowUp', true, variant)).toEqual({ ...block, h: 1 });
    expect(nudgeBlock({ ...block, h: 1 }, 'ArrowUp', true, variant)).toEqual({ ...block, h: 1 });
    expect(nudgeBlock(block, 'Enter', false, variant)).toBeNull();
  });
});

/** A fake of the service's layout calls, recording them in order. */
function fakeApi(created = 'club-tv-2') {
  const calls: string[] = [];
  const answer = (id: string): LayoutDetail => ({ ...clubTv(), id });
  const api = {
    createLayout: vi.fn(async (layout: NewLayout) => {
      calls.push(`create ${layout.name} ${layout.copy_of ?? '-'} ${layout.layout ? 'L' : '-'}`);
      return answer(created);
    }),
    updateLayout: vi.fn(async (id: string, change: LayoutChange) => {
      calls.push(`update ${id} ${change.name}`);
      return answer(id);
    }),
    putLayoutFile: vi.fn(async (id: string, path: string, _file: Blob) => {
      calls.push(`put ${id} ${path}`);
      return answer(id);
    }),
    deleteLayoutFile: vi.fn(async (id: string, path: string) => {
      calls.push(`delete ${id} ${path}`);
      return answer(id);
    }),
  };
  return { api, calls };
}

const invalid = (details: { reason?: string; field?: string; file?: string }) =>
  new ApiError('layout_invalid', undefined, details);

describe('saving', () => {
  /** club-tv with a new sponsor image and a new logo, the logo's block
   * removed again. */
  function changed(): LayoutDraft {
    const objectUrl = objectUrls();
    let draft = setBlockImage(draftFrom(clubTv(), 'Club'), 'wide', 2, png(), objectUrl);
    draft = setBlockImage(draft, 'tall', 2, png(), objectUrl);
    const tall = removeBlock(draft.layout.variants.tall!, 2);
    return { ...draft, layout: withVariant(draft.layout, 'tall', tall) };
  }

  it('puts only the new images the layout names', () => {
    expect(fileSteps(changed()).map((step) => step.path)).toEqual(['images/image.png']);
  });

  it('creates a copy, then puts its images, then its layout', async () => {
    const { api, calls } = fakeApi();
    const created = vi.fn();
    const saved = await saveLayout(api, { editing: null, copyOf: 'club-tv' }, changed(), created);
    expect(calls).toEqual([
      'create Club club-tv -',
      'put club-tv-2 images/image.png',
      'update club-tv-2 Club',
    ]);
    expect(created).toHaveBeenCalledWith('club-tv-2', expect.objectContaining({ name: 'Club' }));
    expect(saved.id).toBe('club-tv-2');
    const change = api.updateLayout.mock.calls[0][1];
    expect(change.layout.variants.wide.blocks[2].image).toBe('images/image.png');
  });

  it('copies into a package made here, moving its images where the package has some', async () => {
    const { api, calls } = fakeApi('club/club');
    const source = clubTv();
    const moved = withPaths(
      source,
      new Map([
        ['images/sponsor.png', 'images/sponsor-2.png'],
        ['images/club.svg', 'images/club-2.svg'],
      ]),
    );
    api.createLayout.mockImplementationOnce(async (layout: NewLayout) => {
      calls.push(`create ${layout.name} in ${layout.package?.id}`);
      return {
        ...moved,
        id: 'club/club',
        files: { 'images/sponsor-2.png': '/s2', 'images/club-2.svg': '/c2' },
        other_files: ['images/club.svg', 'images/image.png', 'images/sponsor.png'],
      };
    });
    const created = vi.fn();
    const target = {
      editing: null,
      copyOf: 'club-tv',
      copied: readLayout(source.layout)!,
      package: { id: 'club' },
    };
    const draft = setBlockImage(draftFrom(source, 'Club'), 'wide', 2, png(), objectUrls());
    await saveLayout(api, target, draft, created);
    expect(calls).toEqual([
      'create Club in club',
      'put club/club images/image-2.png',
      'update club/club Club',
    ]);
    const sent = api.updateLayout.mock.calls[0][1].layout;
    expect(namedPaths(sent)).toEqual(['images/image-2.png', 'images/club-2.svg']);
    const made: LayoutDraft = created.mock.calls[0][1];
    expect(made.others).toEqual(['images/club.svg', 'images/image.png', 'images/sponsor.png']);
    expect(Object.keys(made.added)).toEqual(['images/image-2.png']);
  });

  it('creates a new one, then sends its layout', async () => {
    const { api, calls } = fakeApi();
    await saveLayout(api, { editing: null, copyOf: null }, starterDraft('Club'));
    expect(calls).toEqual(['create Club - -', 'update club-tv-2 Club']);
  });

  it('changes one of one’s own in place', async () => {
    const { api, calls } = fakeApi();
    await saveLayout(api, { editing: 'club-tv', copyOf: null }, changed());
    expect(calls).toEqual(['put club-tv images/image.png', 'update club-tv Club']);
  });

  it('deletes the images it put when the layout is refused, and throws', async () => {
    const { api, calls } = fakeApi();
    const refusal = invalid({ reason: 'bad_value', field: 'layout.variants.wide.blocks[0].x' });
    api.updateLayout.mockRejectedValueOnce(refusal);
    api.deleteLayoutFile.mockImplementationOnce(async () => {
      calls.push('delete failed');
      throw new ApiError('network');
    });
    await expect(saveLayout(api, { editing: 'club-tv', copyOf: null }, changed())).rejects.toBe(
      refusal,
    );
    expect(calls).toEqual(['put club-tv images/image.png', 'delete failed']);
  });
});

describe('checks before saving', () => {
  it('finds none in a layout read or started', () => {
    expect(draftProblems(draftFrom(clubTv(), 'Club TV'))).toEqual([]);
    expect(draftProblems(starterDraft('Club'))).toEqual([]);
  });

  it('wants a name of 1 to 60 characters, not blank, without control characters', () => {
    const named = (name: string) => draftProblems(starterDraft(name));
    expect(named(' ')).toEqual([{ place: { area: 'name' }, reason: 'bad_value' }]);
    expect(named('x'.repeat(61))).toHaveLength(1);
    expect(named('Club\ttv')).toHaveLength(1);
    expect(named('x'.repeat(60))).toEqual([]);
  });

  it('finds what the service would refuse, at its place', () => {
    const draft = starterDraft('Club');
    const variant = wide(draft.layout);
    const bad = {
      ...variant,
      gap: 300,
      blocks: [{ ...variant.blocks[0], x: 11 }, ...variant.blocks.slice(1)],
    };
    expect(draftProblems({ ...draft, layout: withVariant(draft.layout, 'wide', bad) })).toEqual([
      { place: { area: 'variant', variant: 'wide', key: 'gap' }, reason: 'bad_value' },
      { place: { area: 'block', variant: 'wide', index: 0, key: 'x' }, reason: 'bad_value' },
    ]);
  });
});

describe('where a refusal is', () => {
  const draft = () => draftFrom(clubTv(), 'Club');

  it('finds the field the service names', () => {
    expect(fieldPlace('name')).toEqual({ area: 'name' });
    expect(fieldPlace('layout')).toEqual({ area: 'layout' });
    expect(fieldPlace('layout.variants')).toEqual({ area: 'layout' });
    expect(fieldPlace('layout.variants.wide')).toEqual({
      area: 'variant',
      variant: 'wide',
      key: null,
    });
    expect(fieldPlace('layout.variants.tall.fit_rows[2]')).toEqual({
      area: 'variant',
      variant: 'tall',
      key: 'fit_rows',
    });
    expect(fieldPlace('layout.variants.wide.padding[1]')).toEqual({
      area: 'variant',
      variant: 'wide',
      key: 'padding',
    });
    expect(fieldPlace('layout.variants.wide.blocks')).toEqual({
      area: 'variant',
      variant: 'wide',
      key: 'blocks',
    });
    expect(fieldPlace('layout.variants.phone.blocks[3].x')).toEqual({
      area: 'block',
      variant: 'phone',
      index: 3,
      key: 'x',
    });
    expect(fieldPlace('layout.variants.wide.blocks[1].settings.fit')).toEqual({
      area: 'block',
      variant: 'wide',
      index: 1,
      key: 'settings',
      setting: 'fit',
    });
    expect(fieldPlace('layout.variants.wide.blocks[1]')).toEqual({
      area: 'block',
      variant: 'wide',
      index: 1,
      key: null,
    });
    expect(fieldPlace('layout.variants.wide.other')).toEqual({
      area: 'variant',
      variant: 'wide',
      key: null,
    });
    expect(fieldPlace('layout.variants.huge')).toEqual({ area: 'layout' });
    expect(fieldPlace('elsewhere')).toBeNull();
  });

  it('finds the block of an image refused by its path', () => {
    const at = (file: string) =>
      refusalPlace(invalid({ reason: 'type_mismatch', file }), draft(), t);
    expect(at('images/sponsor.png')?.place).toEqual({
      area: 'block',
      variant: 'wide',
      index: 2,
      key: 'image',
    });
    expect(at('images/club.svg')?.place).toEqual({
      area: 'block',
      variant: 'tall',
      index: 2,
      key: 'image',
    });
    expect(at('images/unknown.png')).toBeNull();
  });

  it('says the reason, or the code’s text for a reason it does not know', () => {
    const known = refusalPlace(invalid({ reason: 'bad_value', field: 'name' }), draft(), t);
    expect(known?.text).toBe(t('extensions.reason.bad_value'));
    const unknown = refusalPlace(invalid({ reason: 'new', field: 'name' }), draft(), t);
    expect(unknown?.text).toBe(t('api_error.layout_invalid'));
  });

  it('has no place for other refusals', () => {
    expect(refusalPlace(new ApiError('unknown_layout'), draft(), t)).toBeNull();
    expect(refusalPlace(new Error('x'), draft(), t)).toBeNull();
    expect(refusalPlace(invalid({ reason: 'bad_value' }), draft(), t)).toBeNull();
  });
});
