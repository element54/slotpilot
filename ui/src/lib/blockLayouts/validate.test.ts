/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { manifestProblems, type Reason } from '../appearance/validate';
import { MAX_BLOCKS, MAX_SETTINGS, MAX_SETTING_TEXT_CHARS, starterLayout } from './format';
import { layoutProblems, readLayout } from './validate';

// The examples of layouts in schemas/examples/, which the service's parser
// is tested against as well (crates/slotpilot-store/tests/schema.rs).
const folder = new URL('../../../../schemas/examples/', import.meta.url);
const examples = readdirSync(folder)
  .filter((name) => /^extension\.v1\.(invalid-)?layout.*\.json$/.test(name))
  .map((name) => ({
    name: name.replace(/^extension\.v1\.|\.json$/g, ''),
    manifest: JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as Record<string, unknown>,
  }));

const variants = 'layouts[0].variants';
const firstBlock = `${variants}.wide.blocks[0]`;

/** What the service answers for each invalid example: its first problem
 * (`each_invalid_layout_example_is_refused_for_its_rule`). */
const refused: Record<string, [Reason, string]> = {
  'invalid-layout-block-type': ['bad_value', `${firstBlock}.block`],
  'invalid-layout-fit-row': ['bad_value', `${variants}.wide.fit_rows[0]`],
  'invalid-layout-grid': ['bad_value', `${variants}.wide.columns`],
  'invalid-layout-image': ['unknown_value', `${firstBlock}.image`],
  'invalid-layout-no-wide': ['bad_value', `${variants}.wide`],
  'invalid-layout-none': ['bad_value', variants],
  'invalid-layout-outside': ['bad_value', `${firstBlock}.x`],
  'invalid-layout-setting': ['bad_value', `${firstBlock}.settings.seconds`],
  'invalid-layout-too-many-blocks': ['bad_value', `${variants}.wide.blocks`],
  'invalid-layout-unknown-value': ['unknown_value', `${firstBlock}.rotate`],
  'invalid-layout-variant': ['unknown_value', `${variants}.square`],
};

const first = (problems: { reason: Reason; field: string }[]) =>
  problems.length === 0 ? null : [problems[0].reason, problems[0].field];

/** The problems of a whole manifest of layouts. */
const manifestOf = (manifest: unknown) =>
  manifestProblems(manifest, { layouts: (layout, at) => layoutProblems(layout, at) });

const example = (name: string) => examples.find((entry) => entry.name === name)!.manifest;
/** The first layout of the example, without its id and name. */
const full = (() => {
  const [layout] = example('layout').layouts as Record<string, unknown>[];
  const { id: _id, name: _name, ...rest } = layout!;
  return rest;
})();

/** `base` with the value at the JSON pointer `path` set, or removed for
 * `undefined`. */
function withValue(base: unknown, path: string, value: unknown): unknown {
  const copy = structuredClone(base) as Record<string, unknown>;
  const keys = path.split('/').slice(1);
  const last = keys.pop()!;
  let parent: Record<string, unknown> | unknown[] = copy;
  for (const key of keys) {
    parent = (parent as Record<string, unknown>)[key] as Record<string, unknown>;
  }
  if (Array.isArray(parent)) {
    if (value === undefined) parent.splice(Number(last), 1);
    else parent[Number(last)] = value;
  } else if (value === undefined) {
    delete parent[last];
  } else {
    parent[last] = value;
  }
  return copy;
}

describe('the examples of layouts', () => {
  it('are all there', () => {
    const names = examples.map((entry) => entry.name);
    expect(names).toContain('layout');
    expect(names).toContain('layout-starter');
    expect(names.filter((name) => name.startsWith('invalid-')).sort()).toEqual(
      Object.keys(refused).sort(),
    );
  });

  it('pass where they are valid', () => {
    for (const { name, manifest } of examples) {
      if (!name.startsWith('invalid-')) expect(manifestOf(manifest), name).toEqual([]);
    }
  });

  it('are refused first for the reason and at the field the service gives', () => {
    for (const { name, manifest } of examples) {
      if (name.startsWith('invalid-'))
        expect(first(manifestOf(manifest)), name).toEqual(refused[name]);
    }
  });
});

describe('a layout', () => {
  const set = (path: string, value: unknown) => withValue(full, path, value);
  const without = (path: string) => withValue(full, path, undefined);
  const wide = '/variants/wide';
  const block = '/variants/wide/blocks/0';
  const at = 'layout.variants.wide';
  const tooMany = Array.from({ length: MAX_BLOCKS + 1 }, () => ({
    block: 'clock',
    x: 0,
    y: 0,
    w: 1,
    h: 1,
  }));
  const manySettings = Object.fromEntries(
    Array.from({ length: MAX_SETTINGS + 1 }, (_, n) => [`s${n}`, n]),
  );

  // The same table as the service's test of each rule
  // (crates/slotpilot-store/src/layout_file/tests.rs,
  // `each_rule_is_told_with_its_reason_and_field`).
  const table: [unknown, Reason, string][] = [
    [[], 'bad_manifest', 'layout'],
    [set('/grid', 12), 'unknown_value', 'layout.grid'],
    [without('/variants'), 'bad_value', 'layout.variants'],
    [set('/variants', []), 'bad_value', 'layout.variants'],
    [set('/variants/square', {}), 'unknown_value', 'layout.variants.square'],
    [without(wide), 'bad_value', at],
    [set(wide, 1), 'bad_value', at],
    [set(`${wide}/areas`, []), 'unknown_value', `${at}.areas`],
    [without(`${wide}/columns`), 'bad_value', `${at}.columns`],
    [set(`${wide}/columns`, 0), 'bad_value', `${at}.columns`],
    [set(`${wide}/rows`, 25), 'bad_value', `${at}.rows`],
    [set(`${wide}/rows`, 12.5), 'bad_value', `${at}.rows`],
    [set(`${wide}/rows`, '12'), 'bad_value', `${at}.rows`],
    [set(`${wide}/fit_rows`, 0), 'bad_value', `${at}.fit_rows`],
    [set(`${wide}/fit_rows`, [0, 12]), 'bad_value', `${at}.fit_rows[1]`],
    [set(`${wide}/fit_rows`, [3, 3]), 'bad_value', `${at}.fit_rows[1]`],
    [set(`${wide}/fit_columns`, [-1]), 'bad_value', `${at}.fit_columns[0]`],
    [set(`${wide}/padding`, 32), 'bad_value', `${at}.padding`],
    [set(`${wide}/padding`, [1, 2, 3]), 'bad_value', `${at}.padding`],
    [set(`${wide}/padding`, [0, 201]), 'bad_value', `${at}.padding[1]`],
    [set(`${wide}/gap`, 201), 'bad_value', `${at}.gap`],
    [without(`${wide}/blocks`), 'bad_value', `${at}.blocks`],
    [set(`${wide}/blocks`, tooMany), 'bad_value', `${at}.blocks`],
    [set(block, 'clock'), 'bad_value', `${at}.blocks[0]`],
    [without(`${block}/block`), 'bad_value', `${at}.blocks[0].block`],
    [set(`${block}/block`, 'Header'), 'bad_value', `${at}.blocks[0].block`],
    [set(`${block}/rotate`, 90), 'unknown_value', `${at}.blocks[0].rotate`],
    [set(`${block}/image`, 'images/sponsor.png'), 'unknown_value', `${at}.blocks[0].image`],
    [without(`${block}/x`), 'bad_value', `${at}.blocks[0].x`],
    [set(`${block}/x`, 12), 'bad_value', `${at}.blocks[0].x`],
    [set(`${block}/y`, -1), 'bad_value', `${at}.blocks[0].y`],
    [set(`${block}/w`, 0), 'bad_value', `${at}.blocks[0].w`],
    [set(`${block}/h`, 13), 'bad_value', `${at}.blocks[0].h`],
    [set(`${block}/x`, 1), 'bad_value', `${at}.blocks[0].x`],
    [set('/variants/wide/blocks/1/y', 3), 'bad_value', `${at}.blocks[1].y`],
    [
      set('/variants/wide/blocks/2/image', 'images/sponsor.gif'),
      'wrong_file_kind',
      `${at}.blocks[2].image`,
    ],
    [
      set('/variants/wide/blocks/2/image', '../sponsor.png'),
      'unsafe_path',
      `${at}.blocks[2].image`,
    ],
    [set(`${block}/settings`, []), 'bad_value', `${at}.blocks[0].settings`],
    [set(`${block}/settings`, manySettings), 'bad_value', `${at}.blocks[0].settings`],
    [set(`${block}/settings/Weather`, true), 'bad_value', `${at}.blocks[0].settings.Weather`],
    [set(`${block}/settings/weather`, null), 'bad_value', `${at}.blocks[0].settings.weather`],
    [
      set(`${block}/settings/weather`, { on: true }),
      'bad_value',
      `${at}.blocks[0].settings.weather`,
    ],
    [
      set(`${block}/settings/title`, 'x'.repeat(MAX_SETTING_TEXT_CHARS + 1)),
      'bad_value',
      `${at}.blocks[0].settings.title`,
    ],
    [set('/variants/tall/columns', 30), 'bad_value', 'layout.variants.tall.columns'],
    [set('/variants/phone/blocks/1/h', 4), 'bad_value', 'layout.variants.phone.blocks[1].y'],
  ];

  it('is refused first for each rule with the reason and field the service gives', () => {
    for (const [sample, reason, field] of table) {
      expect(first(layoutProblems(sample)), field).toEqual([reason, field]);
      expect(readLayout(sample), field).toBeNull();
    }
  });

  it('is taken up to the limits', () => {
    const atMost = Array.from({ length: MAX_BLOCKS }, () => ({
      block: 'clock',
      x: 0,
      y: 0,
      w: 1,
      h: 1,
    }));
    const settings = Object.fromEntries(
      Array.from({ length: MAX_SETTINGS }, (_, n) => [`s${n}`, n]),
    );
    const grid = {
      columns: 24,
      rows: 24,
      fit_rows: Array.from({ length: 24 }, (_, n) => n),
      padding: [200, 0],
      gap: 200,
      blocks: [{ block: 'clock', x: 23, y: 0, w: 1, h: 24 }],
    };
    for (const sample of [
      set('/variants/wide/blocks', atMost),
      set('/variants/wide/blocks', []),
      set('/variants/wide', grid),
      set(`${block}/settings`, settings),
      set(`${block}/settings/a${'_'.repeat(31)}`, 'x'.repeat(MAX_SETTING_TEXT_CHARS)),
      // Characters, not UTF-16 units, count.
      set(`${block}/settings/title`, '😀'.repeat(MAX_SETTING_TEXT_CHARS)),
      set(`${block}/settings/level`, -3),
      // Overlapping blocks are drawn one over the other.
      set('/variants/wide/blocks/1', { block: 'clock', x: 0, y: 0, w: 12, h: 12 }),
      // A block the UI does not know is no error.
      set(`${block}/block`, 'weather-radar'),
      // The logo may name an image of its own, or none.
      set(block, { block: 'logo', x: 0, y: 0, w: 1, h: 1 }),
    ]) {
      expect(layoutProblems(sample)).toEqual([]);
    }
  });

  it('names every problem, in the order the service checks', () => {
    const sample = withValue(set(`${wide}/gap`, 201), '/variants/tall/blocks/0/x', 7);
    expect(layoutProblems(sample).map((problem) => problem.field)).toEqual([
      `${at}.gap`,
      'layout.variants.tall.blocks[0].x',
    ]);
  });

  it('checks the settings of a block in the order of their keys', () => {
    const sample = set(`${block}/settings`, { zone: null, alpha: [], weather: true });
    expect(layoutProblems(sample).map((problem) => problem.field)).toEqual([
      `${at}.blocks[0].settings.alpha`,
      `${at}.blocks[0].settings.zone`,
    ]);
  });

  it('checks no more of a block whose type is of no form', () => {
    expect(
      layoutProblems(set(block, { block: 'Clock', x: 99, rotate: 1 })).map((p) => p.field),
    ).toEqual([`${at}.blocks[0].block`]);
  });

  it('names its fields from where the layout is', () => {
    expect(first(layoutProblems(set(`${wide}/gap`, 201), 'draft'))).toEqual([
      'bad_value',
      'draft.variants.wide.gap',
    ]);
  });
});

describe('a layout read', () => {
  it('has every value of its grid, as the service writes it', () => {
    const read = readLayout({
      variants: {
        wide: { columns: 3, rows: 2, blocks: [{ block: 'clock', x: 0, y: 0, w: 3, h: 2 }] },
      },
    });
    expect(read).toEqual({
      variants: {
        wide: {
          columns: 3,
          rows: 2,
          fit_rows: [],
          fit_columns: [],
          padding: [0, 0],
          gap: 0,
          blocks: [{ block: 'clock', x: 0, y: 0, w: 3, h: 2 }],
        },
      },
    });
    expect(Object.keys(read!.variants)).toEqual(['wide']);
    expect(Object.keys(read!.variants.wide.blocks[0])).toEqual(['block', 'x', 'y', 'w', 'h']);
  });

  it('keeps images and settings, and leaves out settings that are empty', () => {
    const read = readLayout(withValue(full, '/variants/wide/blocks/1/settings', {}))!;
    const blocks = read.variants.wide.blocks;
    expect(blocks[0].settings).toEqual({ weather: true });
    expect('settings' in blocks[1]).toBe(false);
    expect(blocks[2].image).toBe('images/sponsor.png');
    expect(blocks[3].settings).toEqual({ gusts: 2.5, unit: 'km/h' });
    expect(Object.keys(blocks[3].settings!)).toEqual(['gusts', 'unit']);
    expect(read.variants.phone!.padding).toEqual([0, 0]);
  });

  it('reads back the same once written', () => {
    for (const layout of [readLayout(full)!, starterLayout()]) {
      expect(readLayout(structuredClone(layout))).toEqual(layout);
    }
    expect(readLayout(starterLayout())).toEqual(starterLayout());
  });

  it('is a copy, not the value given', () => {
    const given = structuredClone(full) as { variants: { wide: { fit_rows: number[] } } };
    const read = readLayout(given)!;
    given.variants.wide.fit_rows.push(5);
    expect(read.variants.wide.fit_rows).toEqual([0, 11]);
  });
});
