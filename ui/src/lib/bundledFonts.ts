// The fonts shipped with the UI under /fonts/, named once in
// `schemas/slotpilot.bundled-fonts.json` (held in step with fonts.css,
// certificates.css and the files by the tests). A theme may name any of
// them without files of its own; see docs/development/extensions.md.

import file from '../../../schemas/slotpilot.bundled-fonts.json';

/** The stylesheet linked on every page (index.html). */
export const EVERY_PAGE_STYLESHEET = '/fonts/fonts.css';

export interface BundledFontFile {
  /** Its address, under /fonts/. */
  file: string;
  /** A weight (`700`) or a range of weights (`100 900`). */
  weight: string;
  style: 'normal' | 'italic';
  /** The characters it covers, as in CSS; all when left out. */
  unicode_range?: string;
}

export interface BundledFont {
  family: string;
  /** The stylesheet under /fonts/ that declares it. */
  stylesheet: string;
  files: BundledFontFile[];
}

export interface BundledFontList {
  format: 'slotpilot.bundled-fonts';
  families: BundledFont[];
}

/** Every bundled font family, in the order of the list. */
export const bundledFonts: readonly BundledFont[] = (file as BundledFontList).families;

const byFamily = new Map(bundledFonts.map((font) => [font.family, font]));

export function bundledFont(family: string): BundledFont | undefined {
  return byFamily.get(family);
}

/** Whether every page has the font already, so nothing needs to declare
 * it again. */
export function loadedOnEveryPage(font: BundledFont): boolean {
  return font.stylesheet === EVERY_PAGE_STYLESHEET;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const WEIGHT = /^\d{1,4}(?: \d{1,4})?$/;
const FILE = /^\/fonts\/[a-z0-9-]+\.woff2$/;
const STYLESHEET = /^\/fonts\/[a-z0-9-]+\.css$/;

/** What is wrong with a list of bundled fonts, each problem in a line;
 * none for a valid one. Only tests use it, to hold the built-in file to
 * its form. */
export function bundledFontProblems(file: unknown): string[] {
  if (!isRecord(file)) return ['not an object'];
  const problems: string[] = [];
  if (file.format !== 'slotpilot.bundled-fonts')
    problems.push('format: not slotpilot.bundled-fonts');
  if (!Array.isArray(file.families)) return [...problems, 'families: not a list'];
  const families = new Set<string>();
  const files = new Set<string>();
  file.families.forEach((font: unknown, index) => {
    if (!isRecord(font)) {
      problems.push(`families[${index}]: not an object`);
      return;
    }
    const where = typeof font.family === 'string' ? font.family : `families[${index}]`;
    if (typeof font.family !== 'string' || !/^[\p{L}\p{N} _-]{1,60}$/u.test(font.family)) {
      problems.push(`${where}: family not a name`);
    } else if (families.has(font.family)) {
      problems.push(`${where}: listed twice`);
    } else {
      families.add(font.family);
    }
    if (typeof font.stylesheet !== 'string' || !STYLESHEET.test(font.stylesheet)) {
      problems.push(`${where}: stylesheet not under /fonts/`);
    }
    if (!Array.isArray(font.files) || font.files.length === 0) {
      problems.push(`${where}: no files`);
      return;
    }
    for (const entry of font.files as unknown[]) {
      if (!isRecord(entry)) {
        problems.push(`${where}: a file not an object`);
        continue;
      }
      if (typeof entry.file !== 'string' || !FILE.test(entry.file)) {
        problems.push(`${where}: file ${String(entry.file)} not a .woff2 under /fonts/`);
      } else if (files.has(entry.file)) {
        problems.push(`${where}: file ${entry.file} listed twice`);
      } else {
        files.add(entry.file);
      }
      const weights =
        typeof entry.weight === 'string' && WEIGHT.test(entry.weight)
          ? entry.weight.split(' ').map(Number)
          : [];
      if (
        weights.length === 0 ||
        weights.some((weight) => weight < 1 || weight > 1000) ||
        (weights.length === 2 && weights[0] > weights[1])
      ) {
        problems.push(`${where}: weight ${String(entry.weight)} not 1 to 1000 or a range`);
      }
      if (entry.style !== 'normal' && entry.style !== 'italic') {
        problems.push(`${where}: style ${String(entry.style)} not normal or italic`);
      }
      if ('unicode_range' in entry && typeof entry.unicode_range !== 'string') {
        problems.push(`${where}: unicode_range not text`);
      }
      for (const key of Object.keys(entry)) {
        if (!['file', 'weight', 'style', 'unicode_range'].includes(key)) {
          problems.push(`${where}: ${key} unknown`);
        }
      }
    }
  });
  return problems;
}
