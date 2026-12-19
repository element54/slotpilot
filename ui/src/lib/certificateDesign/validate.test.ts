/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { Reason } from '../appearance/validate';
import {
  MAX_FIELDS,
  MAX_FONTS,
  MAX_TEXT_CHARS,
  certificateProblems,
  defaultMinSize,
  extensionProblems,
  fieldKeys,
  fieldKinds,
  isTextKind,
  pageSize,
} from './validate';

// The examples of certificate designs in schemas/examples/, which the
// service's parser is tested against as well
// (crates/slotpilot-store/tests/schema.rs).
const folder = new URL('../../../../schemas/examples/', import.meta.url);
const examples = readdirSync(folder)
  .filter((name) => /^extension\.v1\.(invalid-)?certificate.*\.json$/.test(name))
  .map((name) => ({
    name: name.replace(/^extension\.v1\.|\.json$/g, ''),
    manifest: JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as Record<string, unknown>,
  }));

/** Where the fields of the first design of a manifest are. */
const inManifest = 'certificates[0].fields';
/** Where the fields of a design alone are. */
const at = 'certificate.fields';

/** What the service answers for each invalid example: its first problem. */
const refused: Record<string, [Reason, string]> = {
  'invalid-certificate-color': ['bad_color', `${inManifest}[0].color`],
  'invalid-certificate-family': ['bad_family', `${inManifest}[0].font.family`],
  'invalid-certificate-field-kind': ['bad_value', `${inManifest}[0].kind`],
  'invalid-certificate-follows': ['bad_value', `${inManifest}[1].follows.field`],
  'invalid-certificate-min-size': ['bad_value', `${inManifest}[0].min_size`],
  'invalid-certificate-no-text': ['bad_value', `${inManifest}[0].text`],
  'invalid-certificate-outside': ['bad_value', `${inManifest}[0].x`],
  'invalid-certificate-placeholder': ['unknown_placeholder', `${inManifest}[0].text`],
  'invalid-certificate-too-many-fields': ['bad_value', inManifest],
  'invalid-certificate-unknown-family': ['unknown_family', `${inManifest}[0].font.family`],
  'invalid-certificate-unknown-value': ['unknown_value', `${inManifest}[0].opacity`],
};

const first = (problems: { reason: Reason; field: string }[]) =>
  problems.length === 0 ? null : [problems[0].reason, problems[0].field];

const example = (name: string) => examples.find((entry) => entry.name === name)!.manifest;
/** The first design of the example, without its id and name. */
const full = (() => {
  const [design] = example('certificate').certificates as Record<string, unknown>[];
  const { id: _id, name: _name, ...rest } = design!;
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

describe('the examples of certificate designs', () => {
  it('are all there', () => {
    const names = examples.map((entry) => entry.name);
    expect(names).toContain('certificate');
    expect(names).toContain('certificate-minimal');
    expect(names.filter((name) => name.startsWith('invalid-')).sort()).toEqual(
      Object.keys(refused).sort(),
    );
  });

  it('pass where they are valid', () => {
    for (const { name, manifest } of examples) {
      if (!name.startsWith('invalid-')) expect(extensionProblems(manifest), name).toEqual([]);
    }
  });

  it('are refused first for the reason and at the field the service gives', () => {
    for (const { name, manifest } of examples) {
      if (name.startsWith('invalid-'))
        expect(first(extensionProblems(manifest)), name).toEqual(refused[name]);
    }
  });
});

describe('a manifest of themes and certificate designs', () => {
  it('needs a design or a theme, and takes no other kind', () => {
    const { certificates: _, ...rest } = example('certificate-minimal');
    expect(first(extensionProblems(rest))).toEqual(['bad_manifest', '']);
    expect(first(extensionProblems({ ...rest, layouts: [{ id: 'tv', name: 'TV' }] }))).toEqual([
      'kind_unsupported',
      'layouts',
    ]);
    expect(extensionProblems({ ...rest, themes: [{ id: 'theme', name: 'Theme' }] })).toEqual([]);
    expect(
      extensionProblems({
        ...example('certificate-minimal'),
        themes: [{ id: 'theme', name: 'Theme' }],
      }),
    ).toEqual([]);
  });
});

describe('a certificate design', () => {
  const set = (path: string, value: unknown) => withValue(full, path, value);
  const without = (path: string) => withValue(full, path, undefined);
  const tooMany = Array.from({ length: MAX_FIELDS + 1 }, () => ({
    kind: 'logo',
    x: 0,
    y: 0,
    width: 10,
    height: 10,
  }));
  const font = { family: 'F', files: [{ file: 'f.woff2' }] };

  // The same table as the service's test of each rule
  // (crates/slotpilot-store/src/certificate_file.rs).
  const table: [unknown, Reason, string][] = [
    [[], 'bad_manifest', 'certificate'],
    [set('/rotate', 90), 'unknown_value', 'certificate.rotate'],
    [without('/page'), 'bad_value', 'certificate.page'],
    [set('/page', 'a5'), 'bad_value', 'certificate.page'],
    [set('/paper', 'white'), 'bad_color', 'certificate.paper'],
    [set('/background/fit', 'cover'), 'unknown_value', 'certificate.background.fit'],
    [without('/background/file'), 'bad_path', 'certificate.background.file'],
    [set('/background/file', '../frame.svg'), 'unsafe_path', 'certificate.background.file'],
    [set('/logo', 'fonts/club.woff2'), 'wrong_file_kind', 'certificate.logo'],
    [set('/fonts', Array(MAX_FONTS + 1).fill(font)), 'bad_value', 'certificate.fonts'],
    [set('/fonts/0/files', []), 'bad_value', 'certificate.fonts[0].files'],
    [without('/fonts/0/files'), 'bad_value', 'certificate.fonts[0].files'],
    [set('/fonts/0/family', 'Club; serif'), 'bad_family', 'certificate.fonts[0].family'],
    [
      set('/fonts/0/files/0/file', 'images/frame.svg'),
      'wrong_file_kind',
      'certificate.fonts[0].files[0].file',
    ],
    [set('/fonts/0/files/0/weight', 0), 'bad_value', 'certificate.fonts[0].files[0].weight'],
    [set('/fonts', [font, font]), 'bad_value', 'certificate.fonts[1].family'],
    [without('/fields'), 'bad_value', at],
    [set('/fields', tooMany), 'bad_value', at],
    [set('/fields/1', 'run'), 'bad_value', `${at}[1]`],
    [set('/fields/1/kind', 'ribbon'), 'bad_value', `${at}[1].kind`],
    [without('/fields/1/kind'), 'bad_value', `${at}[1].kind`],
    [set('/fields/1/opacity', 1), 'unknown_value', `${at}[1].opacity`],
    [set('/fields/1/fit', 'cover'), 'unknown_value', `${at}[1].fit`],
    [set('/fields/1/text', 'Hi'), 'unknown_value', `${at}[1].text`],
    [set('/fields/2/size', 10), 'unknown_value', `${at}[2].size`],
    [set('/fields/5/layout', 'row'), 'unknown_value', `${at}[5].layout`],
    [set('/fields/5/line_color', '#000'), 'unknown_value', `${at}[5].line_color`],
    [without('/fields/1/x'), 'bad_value', `${at}[1].x`],
    [set('/fields/1/x', -1), 'bad_value', `${at}[1].x`],
    [set('/fields/1/x', '20'), 'bad_value', `${at}[1].x`],
    [set('/fields/1/x', 20.25), 'bad_value', `${at}[1].x`],
    [set('/fields/1/x', 296.1), 'bad_value', `${at}[1].x`],
    [set('/fields/1/x', 41), 'bad_value', `${at}[1].x`],
    [set('/fields/1/y', 203), 'bad_value', `${at}[1].y`],
    [set('/fields/1/width', 0.9), 'bad_value', `${at}[1].width`],
    [set('/fields/1/width', 298), 'bad_value', `${at}[1].width`],
    [set('/fields/1/height', 211), 'bad_value', `${at}[1].height`],
    [set('/page', 'portrait'), 'bad_value', `${at}[0].width`],
    [without('/fields/1/size'), 'bad_value', `${at}[1].size`],
    [set('/fields/1/size', 3.9), 'bad_value', `${at}[1].size`],
    [set('/fields/1/size', 400.1), 'bad_value', `${at}[1].size`],
    [set('/fields/1/min_size', 12.1), 'bad_value', `${at}[1].min_size`],
    [set('/fields/1/min_size', 3), 'bad_value', `${at}[1].min_size`],
    [set('/fields/1/color', '#12345'), 'bad_color', `${at}[1].color`],
    [set('/fields/1/align', 'justify'), 'bad_value', `${at}[1].align`],
    [set('/fields/1/font', 'Inter'), 'bad_value', `${at}[1].font`],
    [set('/fields/1/font', {}), 'bad_family', `${at}[1].font.family`],
    [set('/fields/1/font', { family: 'Club, serif' }), 'bad_family', `${at}[1].font.family`],
    [set('/fields/1/font', { family: 'Arial' }), 'unknown_family', `${at}[1].font.family`],
    [set('/fields/1/font', { family: 'Inter', weight: 1001 }), 'bad_value', `${at}[1].font.weight`],
    [
      set('/fields/1/font', { family: 'Inter', weight: '700' }),
      'bad_value',
      `${at}[1].font.weight`,
    ],
    [
      set('/fields/1/font', { family: 'Inter', style: 'oblique' }),
      'bad_value',
      `${at}[1].font.style`,
    ],
    [set('/fields/1/font', { family: 'Inter', size: 3 }), 'unknown_value', `${at}[1].font.size`],
    [without('/fields/0/text'), 'bad_value', `${at}[0].text`],
    [set('/fields/0/text', ''), 'bad_value', `${at}[0].text`],
    [set('/fields/0/text', 'x'.repeat(MAX_TEXT_CHARS + 1)), 'bad_value', `${at}[0].text`],
    [set('/fields/2/fit', 'tile'), 'bad_value', `${at}[2].fit`],
    [without('/fields/13/file'), 'bad_path', `${at}[13].file`],
    [set('/fields/13/file', 'fonts/club-serif.woff2'), 'wrong_file_kind', `${at}[13].file`],
    [set('/fields/8/layout', 'grid'), 'bad_value', `${at}[8].layout`],
    [set('/fields/8/label_size', 2), 'bad_value', `${at}[8].label_size`],
    [set('/fields/8/label_color', 'grey'), 'bad_color', `${at}[8].label_color`],
    [set('/fields/14/line_color', 'black'), 'bad_color', `${at}[14].line_color`],
    [set('/fields/14/line_width', 5.01), 'bad_value', `${at}[14].line_width`],
    [set('/fields/14/text', '{sig}'), 'unknown_placeholder', `${at}[14].text`],
    [set('/fields/0/text', '{t:titel}'), 'unknown_placeholder', `${at}[0].text`],
    [set('/fields/1/size', 12.345), 'bad_value', `${at}[1].size`],
    [set('/fields/1/wrap_size', 12.1), 'bad_value', `${at}[1].wrap_size`],
    [set('/fields/1/wrap_size', 5), 'bad_value', `${at}[1].wrap_size`],
    [set('/fields/1/valign', 'baseline'), 'bad_value', `${at}[1].valign`],
    [set('/fields/1/line_height', 3.01), 'bad_value', `${at}[1].line_height`],
    [set('/fields/1/letter_spacing', 0.0005), 'bad_value', `${at}[1].letter_spacing`],
    [set('/fields/1/balance_spacing', 1), 'bad_value', `${at}[1].balance_spacing`],
    [set('/fields/1/uppercase', 'yes'), 'bad_value', `${at}[1].uppercase`],
    [set('/fields/1/scale_by_digits', true), 'unknown_value', `${at}[1].scale_by_digits`],
    [set('/fields/3/suffix', { scale: 0.05 }), 'bad_value', `${at}[3].suffix.scale`],
    [set('/fields/3/word', { size: 10, bold: true }), 'unknown_value', `${at}[3].word.bold`],
    [set('/fields/8/rule_width', -1), 'bad_value', `${at}[8].rule_width`],
    [
      set('/fields/8/label_font', { family: 'Arial' }),
      'unknown_family',
      `${at}[8].label_font.family`,
    ],
    [set('/fields/2/valign', 'center'), 'bad_value', `${at}[2].valign`],
    [set('/fields/15/thickness', 0), 'bad_value', `${at}[15].thickness`],
    [set('/fields/16/size', 10), 'unknown_value', `${at}[16].size`],
    [set('/fields/16/color', 'gold'), 'bad_color', `${at}[16].color`],
    [set('/fields/18/follows', { field: 'nobody' }), 'bad_value', `${at}[18].follows.field`],
    [set('/fields/18/follows/gap', 0.25), 'bad_value', `${at}[18].follows.gap`],
    [set('/fields/18/follows/after', 1), 'unknown_value', `${at}[18].follows.after`],
    [set('/fields/18/y', 190), 'bad_value', `${at}[18].y`],
    [set('/fields/17/id', 'Crew'), 'bad_id', `${at}[17].id`],
    [set('/fields/18/follows/gap', 200), 'bad_value', `${at}[18].follows.gap`],
    [set('/fields/17/follows', { gap: 2 }), 'bad_value', `${at}[17].y`],
    [set('/fields/1/rotate', 190), 'bad_value', `${at}[1].rotate`],
    [set('/fields/1/rotate', 0.25), 'bad_value', `${at}[1].rotate`],
    [set('/fields/1/shadow', { x: 11 }), 'bad_value', `${at}[1].shadow.x`],
    [set('/fields/1/shadow', { color: 'brown' }), 'bad_color', `${at}[1].shadow.color`],
    [set('/fields/1/shadow', { blur: 1 }), 'unknown_value', `${at}[1].shadow.blur`],
    [set('/fields/1/box', { border_style: 'dotted' }), 'bad_value', `${at}[1].box.border_style`],
    [set('/fields/1/box', { skew: 46 }), 'bad_value', `${at}[1].box.skew`],
    [set('/fields/1/box', { padding_x: 21 }), 'bad_value', `${at}[1].box.padding_x`],
    [set('/fields/1/box', { radius: -1 }), 'bad_value', `${at}[1].box.radius`],
    [set('/fields/1/box', { fill: 'blue' }), 'bad_color', `${at}[1].box.fill`],
    [set('/fields/1/box', { color: '#ffffff' }), 'unknown_value', `${at}[1].box.color`],
    [set('/fields/2/box', { border_width: 6 }), 'bad_value', `${at}[2].box.border_width`],
    [set('/fields/15/box', {}), 'unknown_value', `${at}[15].box`],
    [set('/fields/16/padding_x', 2), 'unknown_value', `${at}[16].padding_x`],
    [set('/fields/16/border_style', 'wavy'), 'bad_value', `${at}[16].border_style`],
    [set('/fields/8/cell', { radius: 151 }), 'bad_value', `${at}[8].cell.radius`],
    [set('/fields/8/cell_gap', 25), 'bad_value', `${at}[8].cell_gap`],
    [set('/fields/8/icon_size', 0.5), 'bad_value', `${at}[8].icon_size`],
    [set('/fields/8/label_above', 'yes'), 'bad_value', `${at}[8].label_above`],
    [set('/fields/8/per_value', { speed: {} }), 'unknown_value', `${at}[8].per_value.speed`],
    [
      set('/fields/8/per_value', { best: { weight: 0 } }),
      'bad_value',
      `${at}[8].per_value.best.weight`,
    ],
    [
      set('/fields/8/per_value', { best: { fill: 'gold' } }),
      'bad_color',
      `${at}[8].per_value.best.fill`,
    ],
    [
      set('/fields/8/per_value', { best: { size: 3 } }),
      'unknown_value',
      `${at}[8].per_value.best.size`,
    ],
    [
      set('/fields/8/per_value', { best: { icon: 'fonts/bolt.woff2' } }),
      'wrong_file_kind',
      `${at}[8].per_value.best.icon`,
    ],
    [set('/fields/8/per_value', []), 'bad_value', `${at}[8].per_value`],
    [set('/fields/0/text', '{event_run|comma}'), 'unknown_placeholder', `${at}[0].text`],
  ];

  it('is refused first for each rule with the reason and field the service gives', () => {
    for (const [sample, reason, field] of table) {
      expect(first(certificateProblems(sample)), field).toEqual([reason, field]);
    }
  });

  it('is taken up to the limits', () => {
    const club = (full.fonts as unknown[])[0];
    const maxFields = Array.from({ length: MAX_FIELDS }, () => ({
      kind: 'logo',
      x: 0,
      y: 0,
      width: 297,
      height: 210,
    }));
    const fonts = [
      club,
      ...Array.from({ length: MAX_FONTS - 1 }, (_, n) => ({
        family: `F${n + 1}`,
        files: [{ file: 'f.woff2' }],
      })),
    ];
    for (const sample of [
      set('/fields', maxFields),
      set('/fields', []),
      set('/fonts', fonts),
      set('/fields/1/x', 40),
      set('/fields/1/x', 0),
      set('/fields/1/y', 202),
      set('/fields/1/size', 4),
      set('/fields/1/size', 400),
      set('/fields/1/size', 12.5),
      set('/fields/1/size', 268.93),
      set('/fields/1/letter_spacing', -0.06),
      set('/fields/1/line_height', 0.73),
      set('/fields/8/layout', 'table'),
      set('/fields/18/follows/gap', -2.5),
      set('/fields/18/follows', {}),
      set('/fields/1/min_size', 12),
      set('/fields/1/x', 20.1),
      set('/fields/0/text', `${'x'.repeat(MAX_TEXT_CHARS - 2)}\nä`),
      set('/fields/1/font', { family: 'monospace', weight: 1000, style: 'italic' }),
      set('/fields/1/font', { family: 'Inter', weight: 1 }),
      set('/fonts', [club, { family: 'Inter', files: [{ file: 'inter.woff2' }] }]),
      set('/paper', '#00000080'),
      set('/fields/1/rotate', -180),
      set('/fields/1/shadow', { x: -10, y: 10, color: '#000' }),
      set('/fields/1/box', {
        fill: '#fff',
        border_color: '#000',
        border_width: 5,
        border_style: 'dashed',
        radius: 150,
        skew: -45,
        padding_x: 20,
        padding_y: 0,
      }),
      set('/fields/8/per_value', { pole: { weight: 10 }, fastest: { color: '#000' } }),
      set('/fields/8/icon_size', 50),
      set('/fields/0/text', '{place|number} {location_date|dot} {event_run|dash}'),
    ]) {
      expect(certificateProblems(sample)).toEqual([]);
    }
  });

  it('names every problem, not only the first', () => {
    const sample = withValue(set('/paper', 'white'), '/fields/1/color', 'red');
    expect(certificateProblems(sample).map((problem) => problem.field)).toEqual([
      'certificate.paper',
      `${at}[1].color`,
    ]);
  });

  it('names its fields from where the design is', () => {
    expect(first(certificateProblems(set('/paper', 'white'), 'design'))).toEqual([
      'bad_color',
      'design.paper',
    ]);
  });
});

describe('the rules of a design', () => {
  it('know A4 upright and on its side', () => {
    expect(pageSize('portrait')).toEqual({ width: 210, height: 297 });
    expect(pageSize('landscape')).toEqual({ width: 297, height: 210 });
  });

  it('know the kinds of fields and the keys of each', () => {
    expect(fieldKinds).toHaveLength(17);
    expect(fieldKinds.filter(isTextKind)).toHaveLength(11);
    expect(fieldKeys('text')).toEqual([
      'kind',
      'id',
      'x',
      'y',
      'follows',
      'width',
      'height',
      'rotate',
      'text',
      'font',
      'size',
      'min_size',
      'wrap_size',
      'color',
      'align',
      'valign',
      'line_height',
      'letter_spacing',
      'balance_spacing',
      'uppercase',
      'shadow',
      'box',
    ]);
    expect(fieldKeys('image').slice(8)).toEqual(['file', 'fit', 'align', 'valign', 'box']);
    expect(fieldKeys('values').slice(-16, -13)).toEqual(['layout', 'label_size', 'label_color']);
    expect(fieldKeys('values').slice(-5)).toEqual([
      'label_above',
      'cell',
      'cell_gap',
      'icon_size',
      'per_value',
    ]);
    expect(fieldKeys('signature').slice(-2)).toEqual(['line_color', 'line_width']);
    expect(fieldKeys('signature')).toContain('text');
    expect(fieldKeys('place').slice(-3)).toEqual(['scale_by_digits', 'suffix', 'word']);
    expect(fieldKeys('line').slice(8)).toEqual(['color', 'thickness']);
    expect(fieldKeys('box').slice(8)).toEqual([
      'color',
      'border_color',
      'border_width',
      'border_style',
      'radius',
      'skew',
    ]);
  });

  it('take half the size, to a tenth below and at least 4 pt, as the smallest size', () => {
    expect(defaultMinSize(32)).toBe(16);
    expect(defaultMinSize(12.3)).toBe(6.1);
    expect(defaultMinSize(6)).toBe(4);
  });
});
