// The rules of a layout (the `layout` of a package of the kind `layout`),
// as the service checks them (crates/slotpilot-store/src/layout_file.rs):
// the service is the boundary, this mirror gives an editor its answer at
// once. It names every problem it finds, in the order the service checks,
// so the first is the one the service would give. What a block
// understands of its settings is no rule here: a setting it does not know
// is passed over, one of the wrong form gets its default, and a type no
// block has leaves its cells empty. Tested against the examples in
// schemas/examples/ and the service's table of rules. See
// docs/development/views.md, "The layout format in the UI".

import { Problems, type ThemeProblem } from '../appearance/validate';
import { isBlockType } from '../views/blockEntries';
import { SETTING_KEY } from '../views/directory';
import {
  IMAGE_BLOCKS,
  MAX_BLOCKS,
  MAX_GRID,
  MAX_SETTINGS,
  MAX_SETTING_TEXT_CHARS,
  MAX_SPACING,
  variantNames,
  type LayoutFile,
  type PlacedBlock,
  type SettingValue,
  type Variant,
} from './format';

/** A problem of a layout, with its reason and field as the service names
 * them (`layout.variants.wide.blocks[3].x`). */
export type LayoutProblem = ThemeProblem;

/** The keys of a variant. */
const VARIANT_KEYS = ['columns', 'rows', 'fit_rows', 'fit_columns', 'padding', 'gap', 'blocks'];
/** The keys of a placed block; `image` only for `IMAGE_BLOCKS`. */
const BLOCK_KEYS = ['block', 'x', 'y', 'w', 'h', 'image', 'settings'];

const join = (field: string, key: string) => `${field}.${key}`;

/** `a` before `b` in the order of their UTF-8 bytes, as the service orders
 * keys: the order of their code points. */
function byBytes(a: string, b: string): number {
  const left = [...a];
  const right = [...b];
  for (let index = 0; index < Math.min(left.length, right.length); index++) {
    const step = left[index].codePointAt(0)! - right[index].codePointAt(0)!;
    if (step !== 0) return step;
  }
  return left.length - right.length;
}

/** The checks of one layout. */
class LayoutChecks extends Problems {
  /** A whole number at `field` from `min` to `max`; `null` (and a problem)
   * if it is none. */
  whole(value: unknown, field: string, min: number, max: number): number | null {
    if (typeof value === 'number' && Number.isInteger(value) && value >= min && value <= max) {
      return value;
    }
    this.add('bad_value', field, `${field} is no whole number from ${min} to ${max}`);
    return null;
  }

  /** The rows or columns at `key`, each one of `count`, each once. */
  fitted(map: Record<string, unknown>, at: string, key: string, count: number): void {
    if (!(key in map)) return;
    const field = join(at, key);
    const list = map[key];
    if (!Array.isArray(list)) {
      this.add('bad_value', field, `${field} is no list`);
      return;
    }
    const seen = new Set<number>();
    list.forEach((entry: unknown, index) => {
      const entryField = `${field}[${index}]`;
      const number = this.whole(entry, entryField, 0, count - 1);
      if (number === null) return;
      if (seen.has(number)) {
        this.add('bad_value', entryField, `${entryField} names ${number} a second time`);
      }
      seen.add(number);
    });
  }

  spacing(value: unknown, field: string): void {
    this.whole(value, field, 0, MAX_SPACING);
  }

  padding(map: Record<string, unknown>, at: string): void {
    if (!('padding' in map)) return;
    const field = join(at, 'padding');
    const value = map.padding;
    if (!Array.isArray(value) || value.length !== 2) {
      this.add(
        'bad_value',
        field,
        `${field} is no list of two spacings, top and bottom, then left and right`,
      );
      return;
    }
    this.spacing(value[0], `${field}[0]`);
    this.spacing(value[1], `${field}[1]`);
  }

  settings(value: unknown, at: string): void {
    const map = this.object(value, at);
    if (map === null) return;
    const keys = Object.keys(map);
    if (keys.length > MAX_SETTINGS) {
      this.add('bad_value', at, `${at} has more than ${MAX_SETTINGS} settings`);
      return;
    }
    for (const key of keys.sort(byBytes)) {
      const field = join(at, key);
      if (!SETTING_KEY.test(key)) {
        this.add(
          'bad_value',
          field,
          `${field}: a setting's key is a lowercase letter and up to 31 of a-z, 0-9 and _`,
        );
        continue;
      }
      if (!isSettingValue(map[key])) {
        this.add(
          'bad_value',
          field,
          `${field} is neither a text of at most ${MAX_SETTING_TEXT_CHARS} characters, a number, nor true or false`,
        );
      }
    }
  }

  /** A placed block on a grid of `columns` and `rows`, `null` where the
   * grid's own size is no valid one (then only what holds on any grid is
   * checked). */
  block(value: unknown, at: string, columns: number | null, rows: number | null): void {
    const map = this.object(value, at);
    if (map === null) return;
    const blockField = join(at, 'block');
    if (!isBlockType(map.block)) {
      this.add(
        'bad_value',
        blockField,
        `${blockField} is no block's type: one built in, such as clock, or a plugin's, <package id>.<name>`,
      );
      return;
    }
    const takesImage = IMAGE_BLOCKS.includes(map.block);
    this.onlyKeys(
      map,
      at,
      BLOCK_KEYS.filter((key) => takesImage || key !== 'image'),
    );
    const columnsMax = columns ?? MAX_GRID;
    const rowsMax = rows ?? MAX_GRID;
    const x = this.whole(map.x, join(at, 'x'), 0, columnsMax - 1);
    const y = this.whole(map.y, join(at, 'y'), 0, rowsMax - 1);
    const w = this.whole(map.w, join(at, 'w'), 1, columnsMax);
    const h = this.whole(map.h, join(at, 'h'), 1, rowsMax);
    if (columns !== null && x !== null && w !== null && x + w > columns) {
      this.add(
        'bad_value',
        join(at, 'x'),
        `${join(at, 'x')} ${x} and the width ${w} reach past the grid's ${columns} columns`,
      );
    }
    if (rows !== null && y !== null && h !== null && y + h > rows) {
      this.add(
        'bad_value',
        join(at, 'y'),
        `${join(at, 'y')} ${y} and the height ${h} reach past the grid's ${rows} rows`,
      );
    }
    if (takesImage && 'image' in map) this.path(map.image, join(at, 'image'), 'image');
    if ('settings' in map) this.settings(map.settings, join(at, 'settings'));
  }

  variant(value: unknown, at: string): void {
    const map = this.object(value, at);
    if (map === null) return;
    this.onlyKeys(map, at, VARIANT_KEYS);
    const columns = this.whole(map.columns, join(at, 'columns'), 1, MAX_GRID);
    const rows = this.whole(map.rows, join(at, 'rows'), 1, MAX_GRID);
    this.fitted(map, at, 'fit_rows', rows ?? MAX_GRID);
    this.fitted(map, at, 'fit_columns', columns ?? MAX_GRID);
    this.padding(map, at);
    if ('gap' in map) this.spacing(map.gap, join(at, 'gap'));
    const blocksField = join(at, 'blocks');
    const blocks = map.blocks;
    if (!Array.isArray(blocks) || blocks.length > MAX_BLOCKS) {
      this.add('bad_value', blocksField, `${blocksField} must list at most ${MAX_BLOCKS} blocks`);
      return;
    }
    blocks.forEach((entry: unknown, index) => {
      this.block(entry, `${blocksField}[${index}]`, columns, rows);
    });
  }

  layout(value: unknown, at: string): void {
    const map = this.object(value, at, 'bad_manifest');
    if (map === null) return;
    this.onlyKeys(map, at, ['variants']);
    const variantsField = join(at, 'variants');
    const variants = this.object(map.variants, variantsField);
    if (variants === null) return;
    this.onlyKeys(variants, variantsField, variantNames);
    for (const name of variantNames) {
      const field = join(variantsField, name);
      if (name in variants) {
        this.variant(variants[name], field);
      } else if (name === 'wide') {
        this.add('bad_value', field, `${field} is missing: every layout has it`);
      }
    }
  }
}

/** Whether `value` is a value a block's setting may have: a text of at
 * most `MAX_SETTING_TEXT_CHARS` characters, a number, or yes or no. */
export function isSettingValue(value: unknown): value is SettingValue {
  return (
    (typeof value === 'string' && [...value].length <= MAX_SETTING_TEXT_CHARS) ||
    (typeof value === 'number' && Number.isFinite(value)) ||
    typeof value === 'boolean'
  );
}

/** What is wrong with a layout, each problem with the field as the service
 * names it: `layout.variants.wide.blocks[3].x` for the layout of a
 * manifest, `<at>.variants.wide.blocks[3].x` for one at `at`. None for a
 * valid one. Whether the images named are in the package only the service
 * can tell. */
export function layoutProblems(layout: unknown, at = 'layout'): LayoutProblem[] {
  const checks = new LayoutChecks();
  checks.layout(layout, at);
  return checks.list;
}

/** A copy of a variant that keeps the rules, every value given. */
function readVariant(value: Record<string, unknown>): Variant {
  const blocks = value.blocks as (PlacedBlock & Record<string, unknown>)[];
  return {
    columns: value.columns as number,
    rows: value.rows as number,
    fit_rows: [...((value.fit_rows as number[] | undefined) ?? [])],
    fit_columns: [...((value.fit_columns as number[] | undefined) ?? [])],
    padding: [...((value.padding as [number, number] | undefined) ?? [0, 0])] as [number, number],
    gap: (value.gap as number | undefined) ?? 0,
    blocks: blocks.map(({ block, x, y, w, h, image, settings }) => {
      const keys = Object.keys(settings ?? {}).sort(byBytes);
      return {
        block,
        x,
        y,
        w,
        h,
        ...(image === undefined ? {} : { image }),
        ...(keys.length === 0
          ? {}
          : { settings: Object.fromEntries(keys.map((key) => [key, settings![key]])) }),
      };
    }),
  };
}

/** The layout `value` as the service reads it, every value of its grids
 * given (as the service writes it back) and settings in the order of their
 * keys; a copy, not `value`. `null` if it breaks a rule
 * (`layoutProblems`). */
export function readLayout(value: unknown): LayoutFile | null {
  if (layoutProblems(value).length > 0) return null;
  const variants = (value as { variants: Record<string, Record<string, unknown>> }).variants;
  return {
    variants: Object.fromEntries(
      variantNames
        .filter((name) => name in variants)
        .map((name) => [name, readVariant(variants[name])]),
    ) as LayoutFile['variants'],
  };
}
