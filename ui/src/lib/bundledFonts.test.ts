/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import file from '../../../schemas/slotpilot.bundled-fonts.json';
import {
  bundledFont,
  bundledFontProblems,
  bundledFonts,
  loadedOnEveryPage,
  type BundledFont,
} from './bundledFonts';

/** The fonts a stylesheet under /fonts/ declares, as the list has them. */
function declaredFonts(css: string, stylesheet: string): BundledFont[] {
  const fonts: BundledFont[] = [];
  for (const [, body] of css.matchAll(/@font-face\s*\{([^}]*)\}/g)) {
    const property = (name: string) =>
      new RegExp(`(?:^|;)\\s*${name}:\\s*([^;]+);`).exec(body)?.[1].trim();
    const family = property('font-family')!.replace(/^'|'$/g, '');
    const source = /url\('\.\/([^']+)'\)/.exec(property('src')!)![1];
    const range = property('unicode-range');
    const entry = {
      file: `/fonts/${source}`,
      weight: property('font-weight')!,
      style: property('font-style') as 'normal' | 'italic',
      ...(range ? { unicode_range: range } : {}),
    };
    const known = fonts.find((font) => font.family === family);
    if (known) known.files.push(entry);
    else fonts.push({ family, stylesheet, files: [entry] });
  }
  return fonts;
}

// Read from disk: Vitest leaves stylesheets out, also with `?raw`.
const fontsCss = readFileSync(new URL('../../public/fonts/fonts.css', import.meta.url), 'utf8');
const certificatesCss = readFileSync(
  new URL('../../public/fonts/certificates.css', import.meta.url),
  'utf8',
);

const fontFiles = Object.keys(import.meta.glob('../../public/fonts/*.woff2')).map((path) =>
  path.replace('../../public', ''),
);

describe('the bundled fonts', () => {
  it('are a valid list', () => {
    expect(bundledFontProblems(file)).toEqual([]);
  });

  it('refuse what is not a valid list', () => {
    const font = (changes: object) => ({
      ...file,
      families: [{ ...file.families[0], ...changes }],
    });
    const files = (changes: object) =>
      font({ files: [{ ...file.families[0].files[0], ...changes }] });
    expect(bundledFontProblems(null)).not.toEqual([]);
    expect(bundledFontProblems({ ...file, format: 'other' })).not.toEqual([]);
    expect(bundledFontProblems(font({ family: 'Bad"Name' }))).not.toEqual([]);
    expect(bundledFontProblems(font({ files: [] }))).not.toEqual([]);
    expect(bundledFontProblems(font({ stylesheet: '../fonts.css' }))).not.toEqual([]);
    expect(bundledFontProblems(files({ file: '/elsewhere/font.woff2' }))).not.toEqual([]);
    expect(bundledFontProblems(files({ weight: '900 100' }))).not.toEqual([]);
    expect(bundledFontProblems(files({ weight: 'bold' }))).not.toEqual([]);
    expect(bundledFontProblems(files({ style: 'oblique' }))).not.toEqual([]);
    expect(
      bundledFontProblems({ ...file, families: [file.families[0], file.families[0]] }),
    ).not.toEqual([]);
  });

  it('are the fonts fonts.css and certificates.css declare', () => {
    expect(bundledFonts).toEqual([
      ...declaredFonts(fontsCss, '/fonts/fonts.css'),
      ...declaredFonts(certificatesCss, '/fonts/certificates.css'),
    ]);
  });

  it('are the font files shipped, each once', () => {
    const listed = bundledFonts.flatMap((font) => font.files.map((entry) => entry.file));
    expect([...listed].sort()).toEqual([...fontFiles].sort());
  });

  it('say which every page loads already', () => {
    expect(bundledFonts.filter(loadedOnEveryPage).map((font) => font.family)).toEqual([
      'Inter',
      'JetBrains Mono',
    ]);
    expect(bundledFont('Jost')?.files).toEqual([
      { file: '/fonts/jost.woff2', weight: '400 700', style: 'normal' },
    ]);
    expect(bundledFont('Comic Sans')).toBeUndefined();
  });
});
