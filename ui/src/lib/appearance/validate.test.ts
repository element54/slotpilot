/// <reference types="node" />
import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { bundledFonts } from '../bundledFonts';
import { designValues } from '../designValues';
import {
  checkPath,
  fileKind,
  isColor,
  isFamily,
  isPartId,
  isReservedId,
  isValidId,
  isWeight,
  manifestProblems,
  BUILTIN_PREFIX,
  RESERVED_IDS,
  themeProblems,
  type Reason,
} from './validate';

// The examples of the manifest's schema, which the service's parser is
// tested against as well (crates/slotpilot-store/tests/schema.rs). Those
// of certificate designs are checked with the designs' own validator, in
// certificateDesign/validate.test.ts, those of layouts with theirs, in
// blockLayouts/validate.test.ts; of plugins, only the service checks the
// manifest (their settings are in form/described.test.ts).
const folder = new URL('../../../../schemas/examples/', import.meta.url);
const examples = readdirSync(folder)
  .filter((name) => /^extension\.v1\..+\.json$/.test(name))
  .filter((name) => !/^extension\.v1\.(invalid-)?(certificate|layout|plugin)/.test(name))
  .map((name) => ({
    name: name.replace(/^extension\.v1\.|\.json$/g, ''),
    manifest: JSON.parse(readFileSync(new URL(name, folder), 'utf8')) as unknown,
  }));

/** What the service answers for each invalid example. */
const reasons: Record<string, Reason> = {
  'invalid-api': 'api_too_new',
  'invalid-color': 'bad_color',
  'invalid-extra': 'unknown_value',
  'invalid-family': 'bad_family',
  'invalid-fit': 'bad_value',
  'invalid-font-file': 'wrong_file_kind',
  'invalid-format': 'wrong_format',
  'invalid-id': 'bad_id',
  'invalid-no-theme': 'bad_manifest',
  'invalid-path': 'unsafe_path',
  'invalid-unknown-family': 'unknown_family',
  'invalid-unknown-value': 'unknown_value',
  'invalid-weight': 'bad_value',
};

const fullManifest = examples.find((example) => example.name === 'full')!.manifest as {
  themes: Record<string, unknown>[];
};
/** The full example's theme, without its id and name. */
const full = (() => {
  const { id: _id, name: _name, ...theme } = fullManifest.themes[0]!;
  return { theme };
})();

/** The full example's theme with `changes` laid over it. */
const theme = (changes: Record<string, unknown>) => ({ ...full.theme, ...changes });

describe('the examples of the schema', () => {
  it('are all there', () => {
    const names = examples.map((example) => example.name);
    expect(names).toContain('full');
    expect(names).toContain('minimal');
    expect(names.filter((name) => name.startsWith('invalid-')).sort()).toEqual(
      Object.keys(reasons).sort(),
    );
  });

  it('pass where they are valid', () => {
    for (const { name, manifest } of examples) {
      if (!name.startsWith('invalid-')) expect(manifestProblems(manifest), name).toEqual([]);
    }
  });

  it('are refused for the reason the service gives where they are not', () => {
    for (const { name, manifest } of examples) {
      if (!name.startsWith('invalid-')) continue;
      const problems = manifestProblems(manifest);
      expect(problems.length, name).toBeGreaterThan(0);
      expect(
        problems.map((problem) => problem.reason),
        name,
      ).toContain(reasons[name]);
    }
  });

  it('name the field of each problem', () => {
    const color = examples.find((example) => example.name === 'invalid-color')!;
    expect(manifestProblems(color.manifest)).toEqual([
      expect.objectContaining({ reason: 'bad_color', field: 'themes[0].dark.accent' }),
    ]);
    const path = examples.find((example) => example.name === 'invalid-path')!;
    expect(manifestProblems(path.manifest)).toEqual([
      expect.objectContaining({ reason: 'unsafe_path', field: 'themes[0].logo.light' }),
    ]);
  });
});

describe('a manifest', () => {
  const manifest = examples.find((example) => example.name === 'minimal')!.manifest as Record<
    string,
    unknown
  >;
  const reasonsOf = (value: unknown) => manifestProblems(value).map((problem) => problem.reason);

  it('is an object of the extension format', () => {
    expect(reasonsOf(null)).toEqual(['bad_manifest']);
    expect(reasonsOf([])).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, format: undefined })).toEqual(['wrong_format']);
  });

  it('is for this interface or an older one', () => {
    expect(reasonsOf({ ...manifest, api: 0 })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, api: 1.5 })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, api: '1' })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, api: 2 })).toEqual(['api_too_new']);
  });

  it('takes the lists it is told to take, themes unless told otherwise', () => {
    const { themes: _, ...common } = manifest;
    const badges = { name: 'Badge', id: 'badge' };
    // A list of parts of a kind not taken: not supported.
    expect(reasonsOf({ ...manifest, layouts: [{ id: 'tv', name: 'TV' }] })).toEqual([
      'kind_unsupported',
    ]);
    expect(reasonsOf({ ...manifest, sounds: [{ id: 'horn', name: 'Horn' }] })).toEqual([
      'kind_unsupported',
    ]);
    const parts = { layouts: () => [] };
    expect(manifestProblems({ ...common, layouts: [badges] }, parts)).toEqual([]);
    expect(manifestProblems({ ...manifest, layouts: [badges] }, parts)).toEqual([
      expect.objectContaining({ reason: 'kind_unsupported', field: 'themes' }),
    ]);
  });

  it('is of the format of lists, not the older one of a kind and a part', () => {
    const { themes, ...common } = manifest;
    const { id: _id, name: _name, ...theme } = (themes as Record<string, unknown>[])[0]!;
    expect(manifestProblems({ ...common, kind: 'theme', theme })).toEqual([
      expect.objectContaining({ reason: 'bad_manifest', field: 'kind' }),
    ]);
  });

  it('holds at least one part, each with an id of its own and a name', () => {
    const { themes: _, ...common } = manifest;
    expect(manifestProblems(common)).toEqual([
      expect.objectContaining({ reason: 'bad_manifest', field: '' }),
    ]);
    expect(reasonsOf({ ...common, themes: [] })).toEqual(['bad_manifest']);
    expect(manifestProblems({ ...common, themes: {} })).toEqual([
      expect.objectContaining({ reason: 'bad_manifest', field: 'themes' }),
    ]);
    expect(manifestProblems({ ...common, themes: ['theme'] })).toEqual([
      expect.objectContaining({ reason: 'bad_manifest', field: 'themes[0]' }),
    ]);
    const twice = [
      { id: 'a', name: 'A' },
      { id: 'a', name: 'B' },
    ];
    expect(manifestProblems({ ...common, themes: twice })).toEqual([
      expect.objectContaining({ reason: 'bad_id', field: 'themes[1].id' }),
    ]);
    for (const id of ['Club', 'a/b', '', 3, undefined]) {
      expect(manifestProblems({ ...common, themes: [{ id, name: 'A' }] }), String(id)).toEqual([
        expect.objectContaining({ reason: 'bad_id', field: 'themes[0].id' }),
      ]);
    }
    for (const name of [' ', 'x'.repeat(61), 1, undefined]) {
      expect(manifestProblems({ ...common, themes: [{ id: 'a', name }] }), String(name)).toEqual([
        expect.objectContaining({ reason: 'bad_manifest', field: 'themes[0].name' }),
      ]);
    }
    expect(
      manifestProblems({ ...common, themes: [{ id: 'a', name: 'A', dark: { bg: 'black' } }] }),
    ).toEqual([expect.objectContaining({ reason: 'bad_color', field: 'themes[0].dark.bg' })]);
    expect(
      manifestProblems({ ...common, themes: [{ id: 'a', name: 'A', page: 'portrait' }] }),
    ).toEqual([expect.objectContaining({ reason: 'unknown_value', field: 'themes[0].page' })]);
  });

  it('runs plugins only of this interface', () => {
    const plugins = [{ id: 'board', name: 'Board', views: [] }];
    expect(reasonsOf({ ...manifest, api: 2, plugins })).toEqual(['api_mismatch']);
  });

  it('has an id, a name and a version', () => {
    expect(reasonsOf({ ...manifest, id: '-plain' })).toEqual(['bad_id']);
    expect(reasonsOf({ ...manifest, id: undefined })).toEqual(['bad_id']);
    expect(reasonsOf({ ...manifest, name: ' ' })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, name: 'x'.repeat(61) })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, name: undefined })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, version: '1.0 beta' })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, version: '.1' })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, author: 'x'.repeat(101) })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, description: 'x'.repeat(501) })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, license: 7 })).toEqual(['bad_manifest']);
    expect(reasonsOf({ ...manifest, version: '1.0.0-rc.1+build-7' })).toEqual([]);
  });

  it('holds nothing else', () => {
    expect(manifestProblems({ ...manifest, homepage: 'x' })).toEqual([
      expect.objectContaining({ reason: 'unknown_value', field: 'homepage' }),
    ]);
  });
});

describe("a part's id", () => {
  it('is a package id and a part id, each of the form of a package id', () => {
    for (const id of ['club/tv', '9/a', `${'a'.repeat(40)}/${'b'.repeat(40)}`]) {
      expect(isPartId(id), id).toBe(true);
    }
    for (const id of ['club', 'club/', '/tv', 'club/tv/x', 'Club/tv', 'club/t v', '', 3]) {
      expect(isPartId(id), String(id)).toBe(false);
    }
  });
});

describe('a theme', () => {
  const reasonsOf = (value: unknown) => themeProblems(value).map((problem) => problem.reason);

  it('may be empty', () => {
    expect(themeProblems({})).toEqual([]);
    expect(themeProblems(full.theme)).toEqual([]);
  });

  it('sets only public colours, in hex', () => {
    expect(reasonsOf(theme({ light: { 'flip-bg': '#000', 'gauge-face': '#11223344' } }))).toEqual(
      [],
    );
    expect(reasonsOf(theme({ light: { 'page-bg': '#000' } }))).toEqual(['unknown_value']);
    expect(reasonsOf(theme({ light: { 'font-text': '#000' } }))).toEqual(['unknown_value']);
    expect(reasonsOf(theme({ light: { 'logo-image': '#000' } }))).toEqual(['unknown_value']);
    expect(reasonsOf(theme({ dark: { bg: 'black' } }))).toEqual(['bad_color']);
    expect(reasonsOf(theme({ dark: { bg: '#0000' } }))).toEqual(['bad_color']);
    expect(reasonsOf(theme({ dark: { bg: 0 } }))).toEqual(['bad_color']);
    expect(reasonsOf(theme({ dark: [] }))).toEqual(['bad_value']);
  });

  it('names fonts by slot, bundled, generic or with files of its own', () => {
    expect(reasonsOf(theme({ fonts: { text: { family: 'Fraunces' } } }))).toEqual([]);
    expect(reasonsOf(theme({ fonts: { text: { family: 'serif' } } }))).toEqual([]);
    expect(reasonsOf(theme({ fonts: { view: { family: 'Jost' } } }))).toEqual(['unknown_value']);
    expect(reasonsOf(theme({ fonts: { text: { family: 'Arial' } } }))).toEqual(['unknown_family']);
    expect(reasonsOf(theme({ fonts: { text: { family: "Club'Sans" } } }))).toEqual(['bad_family']);
    expect(reasonsOf(theme({ fonts: { text: { family: 'Jost', size: 3 } } }))).toEqual([
      'unknown_value',
    ]);
    const files = (list: unknown) => theme({ fonts: { text: { family: 'Club', files: list } } });
    expect(reasonsOf(files([{ file: 'club.otf' }]))).toEqual([]);
    expect(reasonsOf(files([{ file: 'club.woff2', weight: 700, style: 'italic' }]))).toEqual([]);
    expect(reasonsOf(files([]))).toEqual(['bad_value']);
    expect(reasonsOf(files(Array(17).fill({ file: 'club.woff2' })))).toEqual(['bad_value']);
    expect(reasonsOf(files([{ file: 'club.png' }]))).toEqual(['wrong_file_kind']);
    expect(reasonsOf(files([{ file: '/club.woff2' }]))).toEqual(['unsafe_path']);
    expect(reasonsOf(files([{ file: 'club.woff2', style: 'oblique' }]))).toEqual(['bad_value']);
    expect(reasonsOf(files([{ file: 'club.woff2', weight: '0' }]))).toEqual(['bad_value']);
    expect(reasonsOf(files([{ file: 'club.woff2', url: 'x' }]))).toEqual(['unknown_value']);
  });

  it('gives images as paths in the package, and how the background fills the page', () => {
    expect(reasonsOf(theme({ logo: { dark: 'logo.webp' } }))).toEqual([]);
    expect(reasonsOf(theme({ logo: { dark: 'logo.woff2' } }))).toEqual(['wrong_file_kind']);
    expect(reasonsOf(theme({ logo: { dark: 'images/.logo.svg' } }))).toEqual(['bad_path']);
    expect(reasonsOf(theme({ logo: { fit: 'cover' } }))).toEqual(['unknown_value']);
    expect(reasonsOf(theme({ background: { fit: 'tile' } }))).toEqual([]);
    expect(reasonsOf(theme({ background: { fit: 'fill' } }))).toEqual(['bad_value']);
    expect(reasonsOf(theme({ background: 'track.jpg' }))).toEqual(['bad_value']);
  });

  it('holds nothing else', () => {
    expect(themeProblems({ css: 'body{}' })).toEqual([
      expect.objectContaining({ reason: 'unknown_value', field: 'css' }),
    ]);
    expect(reasonsOf(null)).toEqual(['bad_manifest']);
  });
});

describe('the rules of the values', () => {
  it('take colours in hex only', () => {
    for (const color of ['#abc', '#A0B1C2', '#a0b1c2d3']) expect(isColor(color)).toBe(true);
    for (const color of ['abc', '#ab', '#abcd', '#abcdeg', 'red', '#abc;}', ' #abc', 7]) {
      expect(isColor(color)).toBe(false);
    }
  });

  it('take families of letters, digits, spaces, _ and -', () => {
    for (const family of ['Club Sans', 'Ärger_2-Mono', 'x'.repeat(60)]) {
      expect(isFamily(family)).toBe(true);
    }
    for (const family of ['', 'x'.repeat(61), 'Club"Sans', "Club'", 'a;b', 'a\\b', 'a,b', 3]) {
      expect(isFamily(family)).toBe(false);
    }
  });

  it('take weights from 1 to 1000, one or a range', () => {
    for (const weight of [1, 1000, '400', '100 900', '900 100'])
      expect(isWeight(weight)).toBe(true);
    for (const weight of [0, 1001, 1.5, '0', '0400', '100  900', '100-900', 'bold', '', null]) {
      expect(isWeight(weight)).toBe(false);
    }
  });

  it('take ids of a-z, 0-9 and -, and know the reserved ones', () => {
    expect(isValidId('club-colours')).toBe(true);
    expect(isValidId('9')).toBe(true);
    expect(isValidId('x'.repeat(41))).toBe(false);
    expect(isValidId('Club')).toBe(false);
    expect(isValidId('-club')).toBe(false);
    for (const id of ['standard', 'dark', 'vintage', 'slotpilot-neon']) {
      expect(isReservedId(id)).toBe(true);
    }
    expect(isReservedId('club')).toBe(false);
  });

  it('take paths inside the package', () => {
    expect(checkPath('images/logo.svg')).toBeNull();
    expect(checkPath('a/b/c/d.svg')).toBeNull();
    expect(checkPath('a/b/c/d/e.svg')).toBe('bad_path');
    expect(checkPath(`${'x'.repeat(117)}.svg`)).toBe('bad_path');
    expect(checkPath('../logo.svg')).toBe('unsafe_path');
    expect(checkPath('images/./logo.svg')).toBe('unsafe_path');
    expect(checkPath('/logo.svg')).toBe('unsafe_path');
    expect(checkPath('c:logo.svg')).toBe('unsafe_path');
    expect(checkPath('images\\logo.svg')).toBe('unsafe_path');
    expect(checkPath('images//logo.svg')).toBe('bad_path');
    expect(checkPath('.logo.svg')).toBe('bad_path');
    expect(checkPath('logo image.svg')).toBe('bad_path');
    expect(checkPath('logo?.svg')).toBe('bad_path');
  });

  it('tell fonts from images by their extension', () => {
    expect(fileKind('fonts/a.woff2')).toBe('font');
    expect(fileKind('a.ttf')).toBe('font');
    expect(fileKind('a.jpeg')).toBe('image');
    expect(fileKind('a.svg')).toBe('image');
    expect(fileKind('LICENSE')).toBe('text');
    expect(fileKind('a.SVG')).toBeNull();
    expect(fileKind('a.js')).toBeNull();
  });
});

// The handbook's page on the format lists every colour a theme may set,
// with the standard's values; this keeps it true to the list.
describe('the reserved ids', () => {
  // The service's rules (crates/slotpilot-store/src/extensions/mod.rs), which
  // these mirror, read as text.
  const store = new URL('../../../../crates/slotpilot-store/src/', import.meta.url);
  const rust = readFileSync(new URL('extensions/mod.rs', store), 'utf8');
  const strings = (list: string) => [...list.matchAll(/"([^"]*)"/g)].map((match) => match[1]);

  it('are those of the service', () => {
    const list = /pub const RESERVED_IDS: \[&str; (\d+)\] = \[([^\]]*)\];/.exec(rust);
    expect(list).not.toBeNull();
    expect(strings(list![2])).toEqual([...RESERVED_IDS]);
    expect(Number(list![1])).toBe(RESERVED_IDS.length);
  });

  it('start with the prefix of the service', () => {
    const prefix = /pub const BUILTIN_PREFIX: &str = "([^"]*)";/.exec(rust);
    expect(prefix?.[1]).toBe(BUILTIN_PREFIX);
  });

  it('are kept from packages of every kind as the service keeps them', () => {
    const body = /pub fn is_reserved_id\(id: &str\) -> bool \{([^}]*)\}/.exec(rust);
    expect(body?.[1].trim()).toBe('RESERVED_IDS.contains(&id) || id.starts_with(BUILTIN_PREFIX)');
  });

  it('leave themes the names of the certificate designs built in', () => {
    // Only a certificate design may not take them (`is_reserved_for` in
    // the service); the mirror is for themes.
    const certificates = readFileSync(new URL('certificates.rs', store), 'utf8');
    const names = /pub const NAMES: \[&'static str; \d+\] = \[([^\]]*)\];/.exec(certificates);
    expect(names).not.toBeNull();
    expect(strings(names![1])).toHaveLength(5);
    for (const name of strings(names![1])) {
      expect(RESERVED_IDS).not.toContain(name);
      expect(isReservedId(name)).toBe(false);
    }
  });
});

describe("the handbook's theme format", () => {
  const page = readFileSync(
    new URL('../../../../docs/user/src/reference/theme-format.md', import.meta.url),
    'utf8',
  );
  const cell = (text: string) => {
    if (text === '–') return null;
    const like = /^as `([a-z-]+)`$/.exec(text);
    return like ? `as ${like[1]}` : /^`(.*)`$/.exec(text)?.[1];
  };
  // The page shows a base value as a theme would write it: in hex, and a
  // value made of another as `as <name>`.
  const shown = (value: string | undefined) => {
    if (value === undefined) return null;
    const like = /^var\(--([a-z-]+)\)$/.exec(value);
    if (like) return `as ${like[1]}`;
    const rgb = /^rgb\((\d+) (\d+) (\d+) \/ (\d+)%\)$/.exec(value);
    if (!rgb) return value;
    const [red, green, blue, percent] = rgb.slice(1).map(Number);
    const alpha = Math.round((percent * 255) / 100);
    return `#${[red, green, blue, alpha].map((part) => part.toString(16).padStart(2, '0')).join('')}`;
  };

  it('lists every public colour with its areas and the base of each colour scheme', () => {
    const rows = page
      .split('\n')
      .filter((line) => /^\| `[a-z-]+` \| (?:both|display) \|/.test(line))
      .map((line) => line.split('|').map((part) => part.trim()));
    const listed = rows.map(([, name, areas, light, dark]) => ({
      name: cell(name),
      areas,
      light: cell(light),
      dark: cell(dark),
    }));
    expect(listed).toEqual(
      designValues
        .filter((value) => value.public && value.kind === 'color')
        .map((value) => ({
          name: value.name,
          areas: value.areas.length === 2 ? 'both' : value.areas[0],
          light: shown(value.base?.light),
          dark: shown(value.base?.dark),
        })),
    );
  });

  it('names every bundled font', () => {
    for (const font of bundledFonts) expect(page).toContain(`| ${font.family} |`);
  });
});
