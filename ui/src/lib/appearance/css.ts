// The CSS of a theme: the one place that turns a theme into styles, for
// the pages (state.svelte.ts) and later for an editor's draft and its
// preview. A pure function of the theme, the area and the page's origin.
//
// Its rules, `:root[data-area='<area>'][data-theme='<scheme>']`, weigh
// 0,3,0 and so win over the base in app.css (0,2,0). Only what the rules
// of the service allow is written (validate.ts): colours in hex, families
// of safe characters in quotes, and addresses of the theme's files, of a
// draft's `blob:` files or of the bundled fonts, nothing else. What a
// theme does not set, or sets against the rules, is left out, so the base
// shows. See docs/development/extensions.md, "Applying a theme".

import type { Theme } from '../api';
import { bundledFont, loadedOnEveryPage } from '../bundledFonts';
import { designValues, type Area } from '../designValues';
import type { ColorScheme } from '../theme';
import { GENERIC_FAMILIES, isColor, isFamily, isKnownFamily, isWeight } from './validate';

const schemes: readonly ColorScheme[] = ['light', 'dark'];

/** A file of a package as the service serves it: its id, a path of up to
 * four parts of `A-Z a-z 0-9 . _ -` (none starting with a dot) and the
 * version of its content. */
const EXTENSION_FILE =
  /^\/api\/extensions\/[a-z0-9][a-z0-9-]{0,39}\/files\/(?:[A-Za-z0-9_-][A-Za-z0-9._-]*\/){0,3}[A-Za-z0-9_-][A-Za-z0-9._-]*\?v=[0-9a-f]{1,64}$/;
const BLOB_ID = /^[0-9a-fA-F-]{1,64}$/;

/** Whether a theme's image or font may be loaded from `url`: a file of a
 * package (`/api/extensions/<id>/files/<path>?v=<hash>`) or a `blob:` of
 * this page's origin (a draft's file not saved yet). The bundled fonts'
 * addresses come from their table, never from a theme. */
export function isAllowedUrl(url: string, origin: string): boolean {
  if (EXTENSION_FILE.test(url)) return true;
  const prefix = `blob:${origin}/`;
  return url.startsWith(prefix) && BLOB_ID.test(url.slice(prefix.length));
}

/** The image for `scheme`: its own, else the other scheme's (a theme
 * with one logo shows it in both); `null` if none may be shown. */
export function themeImage(
  images: { light: string | null; dark: string | null },
  scheme: ColorScheme,
  origin: string,
): string | null {
  const allowed = (url: string | null) => (url !== null && isAllowedUrl(url, origin) ? url : null);
  const other = scheme === 'light' ? 'dark' : 'light';
  return allowed(images[scheme]) ?? allowed(images[other]);
}

/** The logo of `theme` for `scheme`; `null` for the SlotPilot logo. */
export function themeLogo(theme: Theme | null, scheme: ColorScheme, origin: string): string | null {
  return theme === null ? null : themeImage(theme.logo, scheme, origin);
}

/** A family as CSS names it: a generic one as it is, any other in double
 * quotes; `null` if it is no family a theme may give. */
export function familyCss(family: string): string | null {
  if (!isFamily(family)) return null;
  return GENERIC_FAMILIES.includes(family) ? family : `"${family}"`;
}

/** What follows a theme's family in its stack, per kind of font. */
const FALLBACK: Record<string, string> = {
  numbers: 'ui-monospace, monospace',
};
const DEFAULT_FALLBACK = 'system-ui, sans-serif';

const FORMATS: Record<string, string> = {
  woff2: 'woff2',
  woff: 'woff',
  ttf: 'truetype',
  otf: 'opentype',
};

/** An `@font-face` rule; `family` as CSS writes it (in quotes). */
export interface FontFaceRule {
  family: string;
  src: string;
  weight: string | null;
  style: string | null;
  unicodeRange?: string;
}

/** The `src` of a font at `url`, with its format if its name tells it. */
export function fontSource(url: string): string {
  const extension = /\.([a-z0-9]+)$/.exec(url.split('?')[0])?.[1] ?? '';
  const format = url.startsWith('blob:') ? undefined : FORMATS[extension];
  return format ? `url("${url}") format("${format}")` : `url("${url}")`;
}

/** The CSS of one `@font-face` rule. */
export function fontFaceCss(face: FontFaceRule): string {
  const lines = [`font-family: ${face.family};`, `src: ${face.src};`];
  if (face.weight !== null) lines.push(`font-weight: ${face.weight};`);
  if (face.style !== null) lines.push(`font-style: ${face.style};`);
  lines.push('font-display: swap;');
  if (face.unicodeRange) lines.push(`unicode-range: ${face.unicodeRange};`);
  return `@font-face {\n${lines.map((line) => `  ${line}`).join('\n')}\n}\n`;
}

/** The faces a font of the theme needs declared, or `null` if the font
 * may not be written: a family against the rules, one without files that
 * is neither bundled nor generic, or own files none of which may load. */
function facesOf(font: Theme['fonts'][string], origin: string): FontFaceRule[] | null {
  const family = familyCss(font.family);
  if (family === null) return null;
  if (font.files.length === 0) {
    if (!isKnownFamily(font.family)) return null;
    const bundled = bundledFont(font.family);
    if (bundled === undefined || loadedOnEveryPage(bundled)) return [];
    return bundled.files.map((file) => ({
      family,
      src: fontSource(file.file),
      weight: file.weight,
      style: file.style,
      unicodeRange: file.unicode_range,
    }));
  }
  const faces = font.files
    .filter(
      (file) =>
        isAllowedUrl(file.url, origin) &&
        (file.weight === null || isWeight(file.weight)) &&
        (file.style === null || file.style === 'normal' || file.style === 'italic'),
    )
    .map((file) => ({ family, src: fontSource(file.url), weight: file.weight, style: file.style }));
  return faces.length > 0 ? faces : null;
}

const SIZES: Record<string, [string, string]> = {
  cover: ['cover', 'no-repeat'],
  contain: ['contain', 'no-repeat'],
  tile: ['auto', 'repeat'],
};

/** The CSS that applies `theme` to the pages of `area`: `@font-face`
 * rules for the fonts it needs, and per colour scheme a rule with its
 * values. Empty for the standard (`null`) and a theme that sets nothing.
 * `origin` is the page's, the only one a `blob:` address may have. */
export function appearanceCss(theme: Theme | null, area: Area, origin: string): string {
  if (theme === null) return '';
  const faces: string[] = [];
  const fonts: [string, string][] = [];
  for (const value of designValues) {
    if (!value.public || value.kind !== 'font' || !value.areas.includes(area)) continue;
    const slot = value.name.replace(/^font-/, '');
    const font = theme.fonts[slot];
    if (font === undefined) continue;
    const own = facesOf(font, origin);
    if (own === null) continue;
    for (const face of own.map(fontFaceCss)) if (!faces.includes(face)) faces.push(face);
    const family = familyCss(font.family)!;
    const stack = GENERIC_FAMILIES.includes(font.family)
      ? family
      : `${family}, ${FALLBACK[slot] ?? DEFAULT_FALLBACK}`;
    fonts.push([value.name, stack]);
  }

  const rules: string[] = [];
  for (const scheme of schemes) {
    const declarations: [string, string][] = [];
    const colors = theme[scheme];
    for (const value of designValues) {
      if (!value.public || value.kind !== 'color' || !value.areas.includes(area)) continue;
      const color = colors[value.name];
      if (isColor(color)) declarations.push([value.name, color]);
    }
    declarations.push(...fonts);
    const logo = themeLogo(theme, scheme, origin);
    if (logo !== null) declarations.push(['logo-image', `url("${logo}")`]);
    const background = area === 'display' ? themeImage(theme.background, scheme, origin) : null;
    if (background !== null) {
      declarations.push(
        ['background-image', `url("${background}")`],
        [
          'background-veil-layer',
          'linear-gradient(var(--background-veil), var(--background-veil))',
        ],
      );
      const size = SIZES[theme.background.fit];
      if (size !== undefined) {
        declarations.push(['background-size', size[0]], ['background-repeat', size[1]]);
      }
      declarations.push(['page-bg', 'transparent']);
    }
    if (declarations.length === 0) continue;
    const body = declarations.map(([name, value]) => `  --${name}: ${value};`).join('\n');
    rules.push(`:root[data-area='${area}'][data-theme='${scheme}'] {\n${body}\n}\n`);
  }
  return [...faces, ...rules].join('');
}
