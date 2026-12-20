// The design values: the CSS custom properties that colour the UI and set
// its type, named once in `schemas/slotpilot.design-values.json` with their
// base values, which `app.css` defines (held in step by the tests). A
// theme sets the public ones; see docs/development/extensions.md.

import file from '../../../schemas/slotpilot.design-values.json';

/** What a value is: a colour, a font stack, an image (`url()` or `none`)
 * or a size. */
export type DesignValueKind = 'color' | 'font' | 'image' | 'size';

/** The part of the UI a page belongs to: the race views and what covers
 * them (`display`), or everything else (`interface`). */
export type Area = 'display' | 'interface';

export const areas: readonly Area[] = ['display', 'interface'];

export const designValueKinds: readonly DesignValueKind[] = ['color', 'font', 'image', 'size'];

/** A value per colour scheme. */
export interface SchemeValues {
  light: string;
  dark: string;
}

export interface DesignValue {
  /** The custom property without its leading `--`. */
  name: string;
  kind: DesignValueKind;
  /** One of `designValueGroups`, which also orders them. */
  group: string;
  /** Whether a theme may set it; internal values stay as app.css has
   * them. */
  public: boolean;
  /** The areas it is defined in and may be set for. */
  areas: Area[];
  /** Its base in app.css, or `null`: no base, the view decides (each
   * place reads it with its own colour as the fallback). */
  base: SchemeValues | null;
  /** Its base in the display, where that differs from `base`. */
  base_display?: SchemeValues;
}

export interface DesignValueList {
  format: 'slotpilot.design-values';
  /** The version of the extension interface the public values belong
   * to: a new public value raises it. */
  api: number;
  groups: string[];
  values: DesignValue[];
}

const list = file as DesignValueList;

/** The version of the extension interface: that of the list of design
 * values, which a new public value raises. */
export const extensionApi: number = list.api;

/** Every design value, in the order of the list. */
export const designValues: readonly DesignValue[] = list.values;

/** The groups of the values, in the order an editor shows them. */
export const designValueGroups: readonly string[] = list.groups;

/** The values a theme may set. */
export const publicDesignValues: readonly DesignValue[] = designValues.filter((v) => v.public);

const byName = new Map(designValues.map((value) => [value.name, value]));

export function designValue(name: string): DesignValue | undefined {
  return byName.get(name);
}

/** The base app.css gives a value in an area and colour scheme, `null`
 * where it has none: the view decides, or the value is not of that
 * area. */
export function baseValue(
  value: DesignValue,
  area: Area,
  scheme: keyof SchemeValues,
): string | null {
  if (value.base === null || !value.areas.includes(area)) return null;
  const base = area === 'display' && value.base_display ? value.base_display : value.base;
  return base[scheme];
}

const NAME = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function schemeProblems(where: string, values: unknown): string[] {
  if (!isRecord(values)) return [`${where}: not an object with light and dark`];
  const problems: string[] = [];
  for (const scheme of ['light', 'dark']) {
    const value = values[scheme];
    if (typeof value !== 'string' || value.trim() === '') {
      problems.push(`${where}.${scheme}: not a value`);
    }
  }
  for (const key of Object.keys(values)) {
    if (key !== 'light' && key !== 'dark') problems.push(`${where}.${key}: unknown`);
  }
  return problems;
}

/** What is wrong with a list of design values, each problem in a line;
 * none for a valid one. Only tests use it, to hold the built-in file to
 * its form. */
export function designValueProblems(file: unknown): string[] {
  if (!isRecord(file)) return ['not an object'];
  const problems: string[] = [];
  if (file.format !== 'slotpilot.design-values')
    problems.push('format: not slotpilot.design-values');
  if (!Number.isInteger(file.api) || (file.api as number) < 1) problems.push('api: not a version');
  const groups = Array.isArray(file.groups) ? file.groups : [];
  if (
    groups.length === 0 ||
    groups.some((group) => typeof group !== 'string' || !NAME.test(group))
  ) {
    problems.push('groups: not a list of names');
  }
  if (new Set(groups).size !== groups.length) problems.push('groups: a group twice');
  if (!Array.isArray(file.values)) return [...problems, 'values: not a list'];
  const seen = new Set<string>();
  file.values.forEach((value: unknown, index) => {
    if (!isRecord(value)) {
      problems.push(`values[${index}]: not an object`);
      return;
    }
    const where = typeof value.name === 'string' ? value.name : `values[${index}]`;
    if (typeof value.name !== 'string' || !NAME.test(value.name)) {
      problems.push(`${where}: name not lower case words joined by -`);
    } else if (seen.has(value.name)) {
      problems.push(`${where}: named twice`);
    } else {
      seen.add(value.name);
    }
    if (!designValueKinds.includes(value.kind as DesignValueKind)) {
      problems.push(`${where}: unknown kind ${String(value.kind)}`);
    }
    if (!groups.includes(value.group))
      problems.push(`${where}: unknown group ${String(value.group)}`);
    if (typeof value.public !== 'boolean') problems.push(`${where}: public not true or false`);
    const valueAreas = Array.isArray(value.areas) ? value.areas : [];
    if (
      valueAreas.length === 0 ||
      valueAreas.some((area) => !areas.includes(area as Area)) ||
      new Set(valueAreas).size !== valueAreas.length
    ) {
      problems.push(`${where}: areas not a list of display and interface`);
    }
    if (value.base !== null) problems.push(...schemeProblems(`${where}.base`, value.base));
    if ('base_display' in value) {
      if (value.base === null || !valueAreas.includes('display')) {
        problems.push(`${where}: base_display without a base in the display`);
      }
      problems.push(...schemeProblems(`${where}.base_display`, value.base_display));
    }
    const known = ['name', 'kind', 'group', 'public', 'areas', 'base', 'base_display'];
    for (const key of Object.keys(value)) {
      if (!known.includes(key)) problems.push(`${where}.${key}: unknown`);
    }
  });
  return problems;
}
