// The layout editor (the layouts tab of the extensions page): a layout,
// a race view of one's own, as a draft (its name, the layout with images
// as paths in the package, the saved images' addresses and the images
// chosen since at `blob:` addresses); its variants; the blocks placed,
// ordered and removed, their settings; the grid's size and spacing;
// where the blocks are as the preview measures them, picking, dragging and
// snapping them onto the lines of the grid; the checks and saving (the
// layout made first for a new one or a copy, then its new images, then
// the layout; the images it put deleted again when that fails) and where
// a refusal shows. Its functions are pure, as the certificate design
// editor's are (certificateEditor.ts), whose geometry it shares
// (frameGeometry.ts). See docs/development/ui.md, "The layout editor".

import { limits } from './limits';
import {
  ApiError,
  apiErrorText,
  type Api,
  type LayoutChange,
  type LayoutDetail,
  type PackageTarget,
} from './api';
import type { Reason } from './appearance/validate';
import { layoutToCopy, type BuiltinLayout } from './blockLayouts/builtin';
import {
  IMAGE_BLOCKS,
  MAX_BLOCKS,
  MAX_GRID,
  MAX_SPACING,
  referenceSizes,
  starterLayout,
  variantNames,
  type DesignSize,
  type LayoutFile,
  type PlacedBlock,
  type SettingValue,
  type Variant,
  type VariantName,
} from './blockLayouts/format';
import { isSettingValue, layoutProblems, readLayout } from './blockLayouts/validate';
import {
  extensionOf,
  nameOf,
  objectUrlOf,
  slug,
  type AddedFile,
  type ObjectUrl,
} from './certificateEditor';
import { reasonOnlyText } from './extensions';
import {
  allFields,
  defaultValues,
  type DescribedField,
  type DescribedGroup,
  type FormValues,
} from './form/described';
import {
  arrowStep,
  clamp,
  pickAt,
  resizedEdges,
  movedEdges,
  type Edges,
  type Frame,
  type Handle,
  type Point,
  type Room,
} from './frameGeometry';
import { labelText, type Language, type MessageKey, type Translate } from './i18n';
import { filesMade, withPaths } from './packageFiles';
import {
  blockEntries,
  blockEntry,
  blockGroupIds,
  type BlockEntry,
  type BlockGroup,
} from './views/blockEntries';
import { SETTING_KEY, viewSettingKinds } from './views/directory';
import { blockOptions } from './views/options';

export type { AddedFile };

/** The longest name of a layout. */
export const MAX_NAME = limits.extension_name_chars;

/** Screens narrower than this, in CSS pixels, only show layouts: their
 * list, a preview, on and off and export, but no editing. */
export const EDIT_MIN_WIDTH = 900;

/** Whether a screen `width` CSS pixels wide edits layouts. */
export const canEditAt = (width: number) => width >= EDIT_MIN_WIDTH;

/** A layout as it is edited. */
export interface LayoutDraft {
  name: string;
  /** The layout, images named by their paths in the package. */
  layout: LayoutFile;
  /** Where the saved images are served, by path (the detail's `files`). */
  saved: Record<string, string>;
  /** The images chosen since, by the path saving puts them at. */
  added: Record<string, AddedFile>;
  /** The paths of the files its package's other parts name (the
   * detail's `other_files`), which an image chosen does not take. */
  others?: string[];
}

/** What finds the entry of a block's type (`blockEntry`). */
export type EntryOf = (type: string) => BlockEntry | null;

// ---- the draft ----

/** A deep copy of plain data (also of a Svelte state's). */
const copyOf = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

/** The draft of the layout `detail` (as `GET /api/layouts/{id}` gives it)
 * named `name`. */
export function draftFrom(detail: LayoutDetail, name: string): LayoutDraft {
  const layout = readLayout(detail.layout) ?? (copyOf(detail.layout) as unknown as LayoutFile);
  return { name, layout, saved: { ...detail.files }, added: {}, others: [...detail.other_files] };
}

/** The draft of a new layout named `name`, on the starter layout (the
 * logo, the clock, the lane cards and the standings, in every variant). */
export function starterDraft(name: string): LayoutDraft {
  return { name, layout: starterLayout(), saved: {}, added: {} };
}

/** The draft of a copy of the race view built in whose layout is
 * `builtin`, named `name`: its layout alone, drawn as a grid. */
export function builtinDraft(builtin: BuiltinLayout, name: string): LayoutDraft {
  return { name, layout: layoutToCopy(builtin), saved: {}, added: {} };
}

/** The name of a copy of the layout `name`. */
export function copyName(t: Translate, name: string): string {
  return t('layout_editor.copy_name', { name });
}

/** The draft as the change saving sends, after its images. */
export function layoutChange(draft: LayoutDraft): LayoutChange {
  return { name: draft.name.trim(), layout: draft.layout };
}

/** The variants of `layout` with each block and its variant's name. */
function placedBlocks(layout: LayoutFile) {
  return variantNames.flatMap((name) =>
    (layout.variants[name]?.blocks ?? []).map((block, index) => ({ name, index, block })),
  );
}

/** The paths of the images the blocks of `layout` name, each once, in the
 * order of the variants and their blocks. */
export function namedPaths(layout: LayoutFile): string[] {
  const paths = placedBlocks(layout).map(({ block }) => block.image);
  return [...new Set(paths.filter((path): path is string => path !== undefined && path !== ''))];
}

/** Where the image at `path` is loaded from: one chosen at its `blob:`
 * address, a saved one at the service's; `null` for none. */
export function fileUrl(draft: LayoutDraft, path: string): string | null {
  return draft.added[path]?.url ?? draft.saved[path] ?? null;
}

/** The `blob:` addresses of the images chosen in the draft, which the
 * editor releases once it closes. */
export function draftUrls(draft: LayoutDraft): string[] {
  return Object.values(draft.added).map((added) => added.url);
}

/** The draft without the images chosen that it no longer names (replaced
 * or their block removed), and their `blob:` addresses to release; the
 * same draft when there are none. */
export function tidyFiles(draft: LayoutDraft): { draft: LayoutDraft; released: string[] } {
  const named = new Set(namedPaths(draft.layout));
  const kept: Record<string, AddedFile> = {};
  const released: string[] = [];
  for (const [path, added] of Object.entries(draft.added)) {
    if (named.has(path)) kept[path] = added;
    else released.push(added.url);
  }
  return released.length === 0
    ? { draft, released }
    : { draft: { ...draft, added: kept }, released };
}

/** The draft as the preview draws it, a `LayoutDetail` (id `draft`) whose
 * `files` hold the saved addresses and the `blob:` ones of the images
 * chosen; `null` while the layout breaks a rule (`readLayout`), so the
 * preview keeps showing the last one that kept them. */
export function previewDetail(draft: LayoutDraft, id = 'draft'): LayoutDetail | null {
  const layout = readLayout(draft.layout);
  if (layout === null) return null;
  const files = { ...draft.saved };
  for (const [path, added] of Object.entries(draft.added)) files[path] = added.url;
  return {
    id,
    name: draft.name,
    version: '',
    enabled: true,
    own: true,
    layout: layout as unknown as LayoutDetail['layout'],
    files,
    other_files: [...(draft.others ?? [])],
  };
}

/** A path in `images/` that no image of the draft has, in any case:
 * `<stem>.<ext>`, else `<stem>-2.<ext>` and on. */
function freePath(draft: LayoutDraft, stem: string, extension: string): string {
  const taken = new Set(
    [
      ...Object.keys(draft.saved),
      ...Object.keys(draft.added),
      ...namedPaths(draft.layout),
      ...(draft.others ?? []),
    ].map((path) => path.toLowerCase()),
  );
  for (let n = 1; ; n++) {
    const path = `images/${n === 1 ? stem : `${stem}-${n}`}.${extension}`;
    if (!taken.has(path.toLowerCase())) return path;
  }
}

/** The draft with `image` shown by the block `index` of its variant
 * `name` (`images/<name>.<ext>` after the file's name, else after the
 * block's type), or without an image (`null`); unchanged for a block that
 * shows no image of the package (`IMAGE_BLOCKS`) or a file that is no
 * image. */
export function setBlockImage(
  draft: LayoutDraft,
  name: VariantName,
  index: number,
  image: Blob | null,
  objectUrl: ObjectUrl = objectUrlOf,
): LayoutDraft {
  const variant = draft.layout.variants[name];
  const block = variant?.blocks[index];
  if (variant === undefined || block === undefined || !IMAGE_BLOCKS.includes(block.block)) {
    return draft;
  }
  if (image === null) {
    const { image: _, ...rest } = block;
    return {
      ...draft,
      layout: withVariant(draft.layout, name, replaceBlock(variant, index, rest)),
    };
  }
  const extension = extensionOf(image, 'image');
  if (extension === null) return draft;
  const stem = slug((nameOf(image) ?? '').replace(/\.[^.]*$/, ''), block.block);
  const path = freePath(draft, stem, extension);
  const placed = replaceBlock(variant, index, { ...block, image: path });
  return {
    ...draft,
    layout: withVariant(draft.layout, name, placed),
    added: { ...draft.added, [path]: { file: image, url: objectUrl(image) } },
  };
}

// ---- variants ----

/** `layout` with its variant `name` as `variant`, the variants in their
 * order. */
export function withVariant(layout: LayoutFile, name: VariantName, variant: Variant): LayoutFile {
  const variants = { ...layout.variants, [name]: variant };
  return {
    variants: Object.fromEntries(
      variantNames.flatMap((each) => (variants[each] ? [[each, variants[each]]] : [])),
    ) as LayoutFile['variants'],
  };
}

/** `layout` with the variant `name` added as a copy of its variant `from`
 * (`wide` where it lacks that one); unchanged when it has `name`. */
export function addVariant(
  layout: LayoutFile,
  name: VariantName,
  from: VariantName = 'wide',
): LayoutFile {
  if (layout.variants[name] !== undefined) return layout;
  const source = layout.variants[from] ?? layout.variants.wide;
  return withVariant(layout, name, structuredClone(source));
}

/** `layout` without its variant `name`; `wide`, which every layout has,
 * stays. */
export function removeVariant(layout: LayoutFile, name: VariantName): LayoutFile {
  if (name === 'wide') return layout;
  const { [name]: _, ...variants } = layout.variants;
  return { variants };
}

// ---- blocks ----

/** A block's place on the grid: its first column and row, from 0, and the
 * columns and rows it spans. */
export type Cells = Pick<PlacedBlock, 'x' | 'y' | 'w' | 'h'>;

/** A cell of the grid, from 0. */
export interface Cell {
  x: number;
  y: number;
}

const overlaps = (a: Cells, b: Cells) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** The first cell, row by row, where a block `w` columns wide and `h` rows
 * high lies on `variant`'s grid over no other block; `null` where there is
 * none. */
export function freeSpot(variant: Variant, w: number, h: number): Cell | null {
  for (let y = 0; y + h <= variant.rows; y++) {
    for (let x = 0; x + w <= variant.columns; x++) {
      if (!variant.blocks.some((block) => overlaps(block, { x, y, w, h }))) return { x, y };
    }
  }
  return null;
}

/** A new block of `entry` for `variant`: at its preferred size (no larger
 * than the grid), at `at` (kept on the grid), else on the first free cells
 * (`freeSpot`), else at the top left over the others. */
export function newBlock(entry: BlockEntry, variant: Variant, at?: Cell): PlacedBlock {
  const w = Math.min(entry.size.preferred[0], variant.columns);
  const h = Math.min(entry.size.preferred[1], variant.rows);
  const spot =
    at === undefined
      ? (freeSpot(variant, w, h) ?? { x: 0, y: 0 })
      : { x: clamp(at.x, 0, variant.columns - w), y: clamp(at.y, 0, variant.rows - h) };
  return { block: entry.type, ...spot, w, h };
}

/** Whether `variant` takes one more block. */
export const canAddBlock = (variant: Variant) => variant.blocks.length < MAX_BLOCKS;

/** `variant` with `block` added on top of the others; unchanged when it
 * has as many as it may. */
export function addBlock(variant: Variant, block: PlacedBlock): Variant {
  return canAddBlock(variant) ? { ...variant, blocks: [...variant.blocks, block] } : variant;
}

/** `variant` with its block `index` replaced by `block`. */
export function replaceBlock(variant: Variant, index: number, block: PlacedBlock): Variant {
  return { ...variant, blocks: variant.blocks.map((each, at) => (at === index ? block : each)) };
}

/** `variant` without its block `index`. */
export function removeBlock(variant: Variant, index: number): Variant {
  return { ...variant, blocks: variant.blocks.filter((_, at) => at !== index) };
}

/** `variant` with its block `from` moved to `to` in the order (the last is
 * drawn on top); unchanged when either is not a block. */
export function moveBlock(variant: Variant, from: number, to: number): Variant {
  const count = variant.blocks.length;
  if (from < 0 || from >= count || to < 0 || to >= count || from === to) return variant;
  const blocks = [...variant.blocks];
  const [block] = blocks.splice(from, 1);
  blocks.splice(to, 0, block);
  return { ...variant, blocks };
}

/** The blocks of `variant` there is none of (a plugin's that is gone,
 * off or too old), which the editor marks; a display leaves their cells
 * empty. */
export function missingBlocks(variant: Variant, entryOf: EntryOf = blockEntry): number[] {
  return variant.blocks.flatMap((block, index) => (entryOf(block.block) === null ? [index] : []));
}

/** The palette: the blocks of `entries` in the groups of `blockGroupIds`,
 * in their order, without empty groups. */
export function paletteGroups(
  entries: readonly BlockEntry[] = blockEntries(),
): { group: BlockGroup; entries: BlockEntry[] }[] {
  return blockGroupIds.flatMap((group) => {
    const inGroup = entries.filter((entry) => entry.group === group);
    return inGroup.length === 0 ? [] : [{ group, entries: inGroup }];
  });
}

/** A block's short name: its title, or for a block there is none of
 * `view.block_missing` with its type. */
export function blockTitle(
  block: PlacedBlock,
  t: Translate,
  language: Language,
  entryOf: EntryOf = blockEntry,
): string {
  const entry = entryOf(block.block);
  return entry === null
    ? t('view.block_missing', { type: block.block })
    : labelText(entry.names.title, t, language);
}

/** A block's accessible name: its title, its first column and row
 * (counted from 1) and its size in cells. */
export function blockLabel(
  block: PlacedBlock,
  t: Translate,
  language: Language,
  entryOf: EntryOf = blockEntry,
): string {
  return t('layout_editor.canvas.block', {
    name: blockTitle(block, t, language, entryOf),
    column: block.x + 1,
    row: block.y + 1,
    columns: block.w,
    rows: block.h,
  });
}

// ---- a block's settings ----

/** The fields of `entry`'s settings a layout can give a value. */
const settingFields = (entry: BlockEntry) =>
  allFields(entry.settings).filter(
    (field) =>
      (viewSettingKinds as readonly string[]).includes(field.type) && SETTING_KEY.test(field.key),
  );

/** The values of `block`'s settings for the form of its settings
 * (`entry.settings`): those the layout gives where they are valid, the
 * defaults for the rest; none for a block there is none of. */
export function blockValues(block: PlacedBlock, entry: BlockEntry | null): FormValues {
  return entry === null ? {} : blockOptions(entry.settings, block.settings ?? {});
}

/** `block` with the settings of `entry` set to `values` as the form gives
 * them: only those that differ from the default are written, the others
 * left out; settings the block does not know stay. The same block for a
 * block there is none of. */
export function withBlockValues(
  block: PlacedBlock,
  entry: BlockEntry | null,
  values: FormValues,
): PlacedBlock {
  if (entry === null) return block;
  const defaults = defaultValues(entry.settings);
  const settings: Record<string, SettingValue> = { ...block.settings };
  for (const field of settingFields(entry)) {
    const value = values[field.key];
    if (isSettingValue(value) && value !== defaults[field.key]) settings[field.key] = value;
    else delete settings[field.key];
  }
  const { settings: _, ...rest } = block;
  return Object.keys(settings).length === 0 ? rest : { ...rest, settings };
}

// ---- the grid ----

/** `variant` on a grid of `columns` × `rows` (each 1 to `MAX_GRID`): its
 * blocks kept on the grid (no larger than it, pushed back onto it), the
 * rows and columns that fit their content only those still there. */
export function withGridSize(variant: Variant, columns: number, rows: number): Variant {
  const cols = clamp(Math.round(columns), 1, MAX_GRID);
  const rws = clamp(Math.round(rows), 1, MAX_GRID);
  const blocks = variant.blocks.map((block) => {
    const w = Math.min(block.w, cols);
    const h = Math.min(block.h, rws);
    return { ...block, x: Math.min(block.x, cols - w), y: Math.min(block.y, rws - h), w, h };
  });
  return {
    ...variant,
    columns: cols,
    rows: rws,
    fit_rows: variant.fit_rows.filter((index) => index < rws),
    fit_columns: variant.fit_columns.filter((index) => index < cols),
    blocks,
  };
}

/** `variant` with its row or column `index` (on `axis`) taking the size of
 * its content (`fit`) or sharing the room left; unchanged when it is so
 * already or there is no such row or column. */
export function withFit(
  variant: Variant,
  axis: 'rows' | 'columns',
  index: number,
  fit: boolean,
): Variant {
  const key = axis === 'rows' ? 'fit_rows' : 'fit_columns';
  const list = variant[key];
  if (index < 0 || index >= variant[axis] || list.includes(index) === fit) return variant;
  const next = fit ? [...list, index].sort((a, b) => a - b) : list.filter((each) => each !== index);
  return { ...variant, [key]: next };
}

/** A value of the grid as its form names it. */
export type GridKey = 'columns' | 'rows' | 'padding_y' | 'padding_x' | 'gap';

/** A number field of the editor's form. */
function numberField(
  key: string,
  t: Translate,
  min: number,
  max: number,
  extra: Partial<DescribedField> = {},
): DescribedField {
  return {
    type: 'number',
    key,
    label: t(`layout_editor.value.${key}` as MessageKey),
    min,
    max,
    step: 1,
    required: true,
    ...extra,
  } as DescribedField;
}

/** The form of a variant's grid (a `DescribedGroup` for the form's
 * components): its columns and rows, and its spacing in design pixels
 * (pixels at the variant's size of reference). Labels in the UI
 * language. */
export function gridForm(t: Translate): DescribedGroup[] {
  const spacing = { unit: 'px' };
  return [
    {
      type: 'group',
      key: 'grid',
      label: t('layout_editor.group.grid'),
      // Once for the three spacings, not under each of them.
      help: t('layout_editor.help.spacing'),
      fields: [
        numberField('columns', t, 1, MAX_GRID),
        numberField('rows', t, 1, MAX_GRID),
        numberField('padding_y', t, 0, MAX_SPACING, spacing),
        numberField('padding_x', t, 0, MAX_SPACING, spacing),
        numberField('gap', t, 0, MAX_SPACING, spacing),
      ],
    },
  ];
}

/** The value of `variant`'s grid the form names `key`. */
export function gridValue(variant: Variant, key: GridKey): number {
  switch (key) {
    case 'padding_y':
      return variant.padding[0];
    case 'padding_x':
      return variant.padding[1];
    default:
      return variant[key];
  }
}

const isWhole = (value: unknown, min: number, max: number): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max;

/** `variant` with the value of its grid the form names `key` set to
 * `value`: a new number of columns or rows keeps the blocks on the grid
 * (`withGridSize`); a value against the rules is set as it is, so that the
 * checks name it. */
export function withGridValue(variant: Variant, key: GridKey, value: number | null): Variant {
  if ((key === 'columns' || key === 'rows') && isWhole(value, 1, MAX_GRID)) {
    return key === 'columns'
      ? withGridSize(variant, value, variant.rows)
      : withGridSize(variant, variant.columns, value);
  }
  const raw = value as number;
  switch (key) {
    case 'padding_y':
      return { ...variant, padding: [raw, variant.padding[1]] };
    case 'padding_x':
      return { ...variant, padding: [variant.padding[0], raw] };
    default:
      return { ...variant, [key]: raw };
  }
}

/** A value of a block's place as its form names it. */
export type PlaceKey = 'x' | 'y' | 'w' | 'h';

/** The form of a block's place on `variant`'s grid (a `DescribedGroup`):
 * its first column and row, counted from 1 as people count, and how many
 * columns and rows it spans. The form is the way to exact cells without
 * dragging. */
export function placeForm(variant: Variant, t: Translate): DescribedGroup[] {
  return [
    {
      type: 'group',
      key: 'place',
      label: t('layout_editor.group.place'),
      fields: [
        numberField('x', t, 1, variant.columns),
        numberField('y', t, 1, variant.rows),
        numberField('w', t, 1, variant.columns),
        numberField('h', t, 1, variant.rows),
      ],
    },
  ];
}

/** The value of `block`'s place the form names `key`: its column and row
 * from 1. */
export function placeValue(block: PlacedBlock, key: PlaceKey): number {
  return key === 'x' || key === 'y' ? block[key] + 1 : block[key];
}

/** `block` with the value of its place the form names `key` set to
 * `value` (a column or row from 1), as it is, so that the checks name
 * what is wrong. */
export function withPlaceValue(
  block: PlacedBlock,
  key: PlaceKey,
  value: number | null,
): PlacedBlock {
  const cell = (key === 'x' || key === 'y') && value !== null ? value - 1 : value;
  return { ...block, [key]: cell };
}

// ---- the grid as the preview draws it ----

/** Where a row or column of the grid starts and ends, in CSS pixels of the
 * preview. */
export type Span = readonly [start: number, end: number];

/** The columns and rows of a variant's grid as drawn. */
export interface GridLines {
  columns: readonly Span[];
  rows: readonly Span[];
}

/** What the preview measured of the variant it draws, in its CSS pixels:
 * the variant, its columns and rows, and the frame of each of its blocks
 * by index (`null` for one not drawn). Rows and columns that take the size
 * of their content are known only so. */
export interface PreviewMeasure extends GridLines {
  variant: VariantName;
  blocks: readonly (Frame | null)[];
}

/** `count` tracks of `size` from `start`, `gap` apart. */
const spansOf = (count: number, start: number, size: number, gap: number): Span[] =>
  Array.from({ length: count }, (_, index) => {
    const from = start + index * (size + gap);
    return [from, from + size] as const;
  });

/** The grid of `variant` (named `name`) on a page of `area`, reckoned as
 * if every row and column shared the room equally (as those that do not
 * take the size of their content do): what the editor goes by until the
 * preview has measured it. */
export function uniformGrid(name: VariantName, variant: Variant, area: DesignSize): GridLines {
  const reference = referenceSizes[name];
  const unit = Math.min(area.width / reference.width, area.height / reference.height);
  const [padY, padX] = [variant.padding[0] * unit, variant.padding[1] * unit];
  const gap = variant.gap * unit;
  const column = (area.width - 2 * padX - (variant.columns - 1) * gap) / variant.columns;
  const row = (area.height - 2 * padY - (variant.rows - 1) * gap) / variant.rows;
  return {
    columns: spansOf(variant.columns, padX, column, gap),
    rows: spansOf(variant.rows, padY, row, gap),
  };
}

/** The grid the editor goes by for `variant` (named `name`): the one the
 * preview measured, while it is of that variant and has its columns and
 * rows, else the reckoned one (`uniformGrid`). */
export function gridOf(
  measure: PreviewMeasure | null,
  name: VariantName,
  variant: Variant,
  area: DesignSize,
): GridLines {
  if (
    measure !== null &&
    measure.variant === name &&
    measure.columns.length === variant.columns &&
    measure.rows.length === variant.rows
  ) {
    return { columns: measure.columns, rows: measure.rows };
  }
  return uniformGrid(name, variant, area);
}

/** The rows and columns of `variant` (named `name`) that take the size of
 * their content but were drawn without size (under a pixel), by index:
 * most blocks have no height or width of their own and fill what they are
 * given, so such a track hides them. Nothing while the preview has not
 * measured this variant's grid. */
export function emptyFits(
  measure: PreviewMeasure | null,
  name: VariantName,
  variant: Variant,
): { rows: number[]; columns: number[] } {
  const none = { rows: [], columns: [] };
  if (
    measure === null ||
    measure.variant !== name ||
    measure.columns.length !== variant.columns ||
    measure.rows.length !== variant.rows
  ) {
    return none;
  }
  const empty = (spans: readonly Span[], fits: readonly number[]) =>
    fits.filter((index) => spans[index] !== undefined && spans[index][1] - spans[index][0] < 1);
  return {
    rows: empty(measure.rows, variant.fit_rows),
    columns: empty(measure.columns, variant.fit_columns),
  };
}

/** The frame of the cells `cells` covers on `grid`; cells past it end at
 * its last row or column. */
export function cellsFrame(cells: Cells, grid: GridLines): Frame {
  const span = (spans: readonly Span[], from: number, count: number): Span => {
    const first = clamp(from, 0, spans.length - 1);
    const last = clamp(from + count - 1, first, spans.length - 1);
    return [spans[first][0], spans[last][1]];
  };
  const [left, right] = span(grid.columns, cells.x, cells.w);
  const [top, bottom] = span(grid.rows, cells.y, cells.h);
  return { x: left, y: top, width: right - left, height: bottom - top };
}

/** The frames of `variant`'s blocks: those the preview reported, while it
 * reported this variant's blocks, else (and for a block it did not draw)
 * the frame of its cells. */
export function blockFrames(
  variant: Variant,
  name: VariantName,
  measure: PreviewMeasure | null,
  grid: GridLines,
): Frame[] {
  const reported =
    measure !== null && measure.variant === name && measure.blocks.length === variant.blocks.length
      ? measure.blocks
      : null;
  return variant.blocks.map((block, index) => reported?.[index] ?? cellsFrame(block, grid));
}

/** What a pointer at `point` takes hold of among the blocks' `frames`: a
 * handle of the `selected` block within `reach` pixels, else the block
 * drawn last there, to move it; `null` on the bare grid. */
export function pickBlock(
  frames: readonly Frame[],
  selected: number | null,
  point: Point,
  reach: number,
): { index: number; handle: Handle | 'move' } | null {
  return pickAt(frames, selected, point, reach);
}

/** The type of the data a block of the palette carries while it is
 * dragged onto the preview: its type. */
export const PALETTE_DRAG = 'application/x-slotpilot-block';

/** How far `value` is from `span`: 0 inside. */
const distance = (value: number, [start, end]: Span) =>
  value < start ? start - value : value > end ? value - end : 0;

/** The index of the span nearest to `value`. */
function nearestSpan(spans: readonly Span[], value: number): number {
  let found = 0;
  for (let index = 1; index < spans.length; index++) {
    if (distance(value, spans[index]) < distance(value, spans[found])) found = index;
  }
  return found;
}

/** The line of the grid nearest to `value` of those `side` gives: the
 * starts of the spans (their index) or their ends (their index + 1). */
function nearestLine(spans: readonly Span[], value: number, side: 0 | 1): number {
  let found = 0;
  for (let index = 1; index < spans.length; index++) {
    if (Math.abs(spans[index][side] - value) < Math.abs(spans[found][side] - value)) found = index;
  }
  return found + side;
}

/** The cell at `point` on `grid`, the nearest one in a gap or outside it:
 * where a block dropped from the palette goes. */
export function cellAt(point: Point, grid: GridLines): Cell {
  return { x: nearestSpan(grid.columns, point.x), y: nearestSpan(grid.rows, point.y) };
}

/** The edges of `cells` in cells. */
const cellEdges = ({ x, y, w, h }: Cells): Edges => ({
  left: x,
  top: y,
  right: x + w,
  bottom: y + h,
});

/** `block` at the cells between `edges`. */
const atEdges = (block: PlacedBlock, edges: Edges): PlacedBlock => ({
  ...block,
  x: edges.left,
  y: edges.top,
  w: edges.right - edges.left,
  h: edges.bottom - edges.top,
});

/** The room of a grid of `columns` × `rows` cells, a block at least one
 * cell. */
const gridRoom = (columns: number, rows: number): Room => ({
  width: columns,
  height: rows,
  min: 1,
});

/**
 * `start` dragged by `dx`, `dy` CSS pixels of the preview on `grid`:
 * moved, its top left corner onto the start of the nearest column and
 * row, or resized at a handle, the edges it moves onto the nearest lines
 * of the grid; at least a cell and on the grid. Rows and columns of
 * different sizes (those that fit their content) snap as they are drawn.
 */
export function dragBlock(
  start: PlacedBlock,
  handle: Handle | 'move',
  dx: number,
  dy: number,
  grid: GridLines,
): PlacedBlock {
  const frame = cellsFrame(start, grid);
  const room = gridRoom(grid.columns.length, grid.rows.length);
  const edges = cellEdges(start);
  if (handle === 'move') {
    const left = nearestLine(grid.columns, frame.x + dx, 0);
    const top = nearestLine(grid.rows, frame.y + dy, 0);
    return atEdges(start, movedEdges(edges, left, top, room));
  }
  const target: Edges = {
    left: nearestLine(grid.columns, frame.x + dx, 0),
    top: nearestLine(grid.rows, frame.y + dy, 0),
    right: nearestLine(grid.columns, frame.x + frame.width + dx, 1),
    bottom: nearestLine(grid.rows, frame.y + frame.height + dy, 1),
  };
  return atEdges(start, resizedEdges(edges, handle, target, room));
}

/** `block` moved a cell by an arrow key `key`, or with `shift` resized by
 * a cell at its right or bottom edge; kept on `variant`'s grid and at
 * least a cell. `null` for another key. */
export function nudgeBlock(
  block: PlacedBlock,
  key: string,
  shift: boolean,
  variant: Variant,
): PlacedBlock | null {
  const arrow = arrowStep(key);
  if (arrow === null) return null;
  const [dx, dy] = arrow;
  const room = gridRoom(variant.columns, variant.rows);
  const edges = cellEdges(block);
  if (!shift) return atEdges(block, movedEdges(edges, block.x + dx, block.y + dy, room));
  const target = { ...edges, right: edges.right + dx, bottom: edges.bottom + dy };
  return atEdges(block, resizedEdges(edges, dx === 0 ? 's' : 'e', target, room));
}

// ---- saving ----

/** An image saving puts, at its path in the package. */
export interface FileStep {
  path: string;
  file: Blob;
}

/** The images saving puts, in the order the layout names them: those
 * chosen that it still names. Nothing is deleted: saving the layout
 * removes the images it no longer names. */
export function fileSteps(draft: LayoutDraft): FileStep[] {
  return namedPaths(draft.layout).flatMap((path) => {
    const added = draft.added[path];
    return added === undefined ? [] : [{ path, file: added.file }];
  });
}

/** The layout saving writes: one of one's own (`editing`), else a new
 * one, maybe a copy of `copyOf` with its layout and images (`copied`, the
 * layout it had when the draft was made of it), in the package `package`
 * says (a new one named as the layout without it). */
export interface SaveTarget {
  editing: string | null;
  copyOf: string | null;
  copied?: LayoutFile;
  package?: PackageTarget;
}

/** The draft once its layout was made as `made`: the images it names
 * where the service put them (a copy's files and the images chosen get
 * other names where the package has them already, `filesMade`), the
 * paths its package's other parts name. */
export function draftMade(
  draft: LayoutDraft,
  made: LayoutDetail,
  copied: LayoutFile | null,
): LayoutDraft {
  const madeLayout = readLayout(made.layout);
  const files = filesMade(
    draft,
    made,
    copied === null ? null : namedPaths(copied),
    madeLayout === null ? [] : namedPaths(madeLayout),
  );
  return {
    name: draft.name,
    layout: withPaths(draft.layout, files.renames),
    saved: files.saved,
    added: files.added,
    others: files.others,
  };
}

/** The service's calls saving makes. */
export type LayoutCalls = Pick<
  Api,
  'createLayout' | 'updateLayout' | 'putLayoutFile' | 'deleteLayoutFile'
>;

/**
 * Saves `draft`: makes the layout first if it is new (on the starter
 * layout, or a copy of `copyOf` with its images, in the package the
 * target says; `created` gets its id and the draft as it is now made,
 * `draftMade`, at once, so that saving again after a refusal changes it),
 * then puts its new images, then sends its name and layout. A refusal
 * stops it there and is thrown, after the images put so far are deleted
 * again (the service keeps an image put but never named).
 */
export async function saveLayout(
  api: LayoutCalls,
  target: SaveTarget,
  draft: LayoutDraft,
  created: (id: string, draft: LayoutDraft) => void = () => {},
): Promise<LayoutDetail> {
  let id = target.editing;
  if (id === null) {
    const copy = target.copyOf === null ? {} : { copy_of: target.copyOf };
    const where = target.package === undefined ? {} : { package: target.package };
    const made = await api.createLayout({ name: draft.name.trim(), ...copy, ...where });
    id = made.id;
    draft = draftMade(draft, made, target.copyOf === null ? null : (target.copied ?? null));
    created(id, draft);
  }
  const change = layoutChange(draft);
  const put: string[] = [];
  try {
    for (const step of fileSteps(draft)) {
      await api.putLayoutFile(id, step.path, step.file);
      put.push(step.path);
    }
    return await api.updateLayout(id, change);
  } catch (error) {
    for (const path of put) {
      // What cannot be deleted stays unnamed; the refusal matters.
      await api.deleteLayoutFile(id, path).catch(() => {});
    }
    throw error;
  }
}

// ---- checks and refusals ----

/** A value of a variant as a whole. */
export type VariantValueKey =
  'columns' | 'rows' | 'fit_rows' | 'fit_columns' | 'padding' | 'gap' | 'blocks';

/** A place in the editor: the name, the layout as a whole, a variant (`key`
 * a value of its grid, `null` for the variant as a whole) or a block of a
 * variant (`key` its value, e.g. `x` or `image`, `null` for the block as
 * a whole; a setting with its key in `setting`). */
export type LayoutPlace =
  | { area: 'name' }
  | { area: 'layout' }
  | { area: 'variant'; variant: VariantName; key: VariantValueKey | null }
  | { area: 'block'; variant: VariantName; index: number; key: string | null; setting?: string };

/** The place of the field the service or the rules in the browser name
 * (`layout.variants.wide.blocks[3].x`, `name`); `null` for none of the
 * editor's. */
export function fieldPlace(field: string): LayoutPlace | null {
  if (field === 'name') return { area: 'name' };
  const rest = /^layout(?:\.(.*))?$/.exec(field);
  if (rest === null) return null;
  const inVariant = /^variants\.(wide|tall|phone)(?:\.(.*))?$/.exec(rest[1] ?? '');
  if (inVariant === null) return { area: 'layout' };
  const variant = inVariant[1] as VariantName;
  const value = inVariant[2] ?? '';
  const block = /^blocks\[(\d+)\](?:\.([a-z_]+)(?:\.([a-z0-9_]+))?)?/.exec(value);
  if (block) {
    const place = {
      area: 'block' as const,
      variant,
      index: Number(block[1]),
      key: block[2] ?? null,
    };
    return block[2] === 'settings' && block[3] !== undefined
      ? { ...place, setting: block[3] }
      : place;
  }
  const key = /^(columns|rows|fit_rows|fit_columns|padding|gap|blocks)(?:[.[].*)?$/.exec(value);
  return { area: 'variant', variant, key: (key?.[1] as VariantValueKey | undefined) ?? null };
}

/** The block that shows the image at `path`; `null` where none does. */
function pathPlace(layout: LayoutFile, path: string): LayoutPlace | null {
  const found = placedBlocks(layout).find(({ block }) => block.image === path);
  return found === undefined
    ? null
    : { area: 'block', variant: found.name, index: found.index, key: 'image' };
}

/** A refusal shown at its place: `layout_invalid` with a `field` of the
 * editor, or a `file` the draft names; its text the reason's (the code's
 * for a reason this UI does not know); `null` for any other refusal. */
export function refusalPlace(
  error: unknown,
  draft: LayoutDraft,
  t: Translate,
): { place: LayoutPlace; text: string } | null {
  if (!(error instanceof ApiError) || error.code !== 'layout_invalid') return null;
  const { field, file, reason } = error.details;
  const place =
    field !== undefined
      ? fieldPlace(field)
      : file !== undefined
        ? pathPlace(draft.layout, file)
        : null;
  if (place === null) return null;
  return { place, text: reasonOnlyText(t, reason) ?? apiErrorText(error, t) };
}

/** A problem the editor finds before saving, at its place. */
export interface DraftProblem {
  place: LayoutPlace;
  reason: Reason;
}

/** What keeps the draft from being saved by the rules the service checks
 * (`layoutProblems`, the API's names), each at its place: the name (1 to
 * 60 characters, not blank, no control characters), then the layout. A
 * block there is none of is no problem: a display leaves it empty. */
export function draftProblems(draft: LayoutDraft): DraftProblem[] {
  const problems: DraftProblem[] = [];
  const name = draft.name;
  if (
    name.trim() === '' ||
    [...name].length > MAX_NAME ||
    /[\u0000-\u001f\u007f-\u009f]/.test(name)
  ) {
    problems.push({ place: { area: 'name' }, reason: 'bad_value' });
  }
  for (const problem of layoutProblems(draft.layout, 'layout')) {
    const place = fieldPlace(problem.field);
    if (place !== null) problems.push({ place, reason: problem.reason });
  }
  return problems;
}
