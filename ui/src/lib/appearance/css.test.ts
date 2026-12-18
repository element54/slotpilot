/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { Theme } from '../api';
import { appearanceCss, familyCss, isAllowedUrl, themeImage, themeLogo } from './css';

const ORIGIN = 'http://race.local:8080';
const BLOB = `${ORIGIN.replace('http', 'blob:http')}/0f4c7d36-5b8e-4a3c-9a49-0b8b1de4c2a7`;

const url = (path: string) => `/api/extensions/club/files/${path}?v=3f1c0a9be2d47c55`;

function theme(changes: Partial<Theme> = {}): Theme {
  return {
    id: 'club',
    name: 'Club colours',
    version: '1.0.0',
    builtin: false,
    light: {},
    dark: {},
    fonts: {},
    logo: { light: null, dark: null },
    background: { light: null, dark: null, fit: 'cover' },
    ...changes,
  };
}

/** The declarations of the rule for an area and colour scheme, by name
 * without `--`; empty if there is no such rule. */
function declarations(css: string, area: string, scheme: string): Record<string, string> {
  const selector = `:root[data-area='${area}'][data-theme='${scheme}']`;
  const start = css.indexOf(`${selector} {`);
  if (start < 0) return {};
  const body = css.slice(css.indexOf('{', start) + 1, css.indexOf('}', start));
  const found: Record<string, string> = {};
  for (const line of body.split(';')) {
    const colon = line.indexOf(':');
    if (colon < 0) continue;
    found[line.slice(0, colon).trim().replace(/^--/, '')] = line.slice(colon + 1).trim();
  }
  return found;
}

/** The `@font-face` rules: family and source of each. */
function fontFaces(css: string): { family: string; src: string }[] {
  return [...css.matchAll(/@font-face \{([^}]*)\}/g)].map((match) => ({
    family: /font-family: ([^;]*);/.exec(match[1])![1],
    src: /src: ([^;]*);/.exec(match[1])![1],
  }));
}

describe('the CSS of a theme', () => {
  it('is nothing for the standard and for a theme that sets nothing', () => {
    expect(appearanceCss(null, 'display', ORIGIN)).toBe('');
    expect(appearanceCss(theme(), 'interface', ORIGIN)).toBe('');
  });

  it('sets the colours per area and colour scheme, more specific than app.css', () => {
    const css = appearanceCss(
      theme({ light: { accent: '#0ea5e9' }, dark: { bg: '#05070a', accent: '#38bdf8' } }),
      'interface',
      ORIGIN,
    );
    expect(css).toContain(":root[data-area='interface'][data-theme='light'] {");
    expect(declarations(css, 'interface', 'light')).toEqual({ accent: '#0ea5e9' });
    expect(declarations(css, 'interface', 'dark')).toEqual({ bg: '#05070a', accent: '#38bdf8' });
    expect(declarations(css, 'display', 'dark')).toEqual({});
  });

  it('leaves out what the theme does not set', () => {
    const css = appearanceCss(theme({ dark: { leader: '#facc15' } }), 'display', ORIGIN);
    expect(declarations(css, 'display', 'light')).toEqual({});
    expect(declarations(css, 'display', 'dark')).toEqual({ leader: '#facc15' });
  });

  it('writes each colour only in its areas: the flip digits and the veil in the display alone', () => {
    const colours = {
      'flip-bg': '#111111',
      'background-veil': '#00000080',
      'gauge-face': '#222222',
      link: '#38bdf8',
    };
    const css = (area: 'display' | 'interface') =>
      declarations(appearanceCss(theme({ dark: colours }), area, ORIGIN), area, 'dark');
    expect(css('display')).toEqual(colours);
    expect(css('interface')).toEqual({ 'gauge-face': '#222222', link: '#38bdf8' });
  });

  it('writes no value that is not a public colour in hex', () => {
    const css = appearanceCss(
      theme({
        dark: {
          accent: 'red;} body { display: none',
          bg: '#05070a; color: red',
          'page-bg': '#000000',
          'lamp-red': '#ff0000',
          'font-text': '#000000',
          fg: '#ffffff',
        },
      }),
      'display',
      ORIGIN,
    );
    expect(declarations(css, 'display', 'dark')).toEqual({ fg: '#ffffff' });
    expect(css).not.toContain('red');
    expect(css).not.toContain('none');
  });

  it('puts the background image with its veil in the display only, the page made clear for it', () => {
    const image = url('images/track.webp');
    const shown = theme({
      background: { light: image, dark: image, fit: 'cover' },
      dark: { 'background-veil': '#000000cc' },
    });
    const display = declarations(appearanceCss(shown, 'display', ORIGIN), 'display', 'dark');
    expect(display).toEqual({
      'background-veil': '#000000cc',
      'background-image': `url("${image}")`,
      'background-veil-layer': 'linear-gradient(var(--background-veil), var(--background-veil))',
      'background-size': 'cover',
      'background-repeat': 'no-repeat',
      'page-bg': 'transparent',
    });
    const css = appearanceCss(shown, 'interface', ORIGIN);
    expect(css).toBe('');
    expect(css).not.toContain('background');
    expect(css).not.toContain('page-bg');
  });

  it('fills the page with the image as the theme says', () => {
    const fit = (value: string) =>
      declarations(
        appearanceCss(
          theme({
            background: {
              light: url('a.png'),
              dark: null,
              fit: value as Theme['background']['fit'],
            },
          }),
          'display',
          ORIGIN,
        ),
        'display',
        'light',
      );
    expect(fit('contain')).toMatchObject({
      'background-size': 'contain',
      'background-repeat': 'no-repeat',
    });
    expect(fit('tile')).toMatchObject({ 'background-size': 'auto', 'background-repeat': 'repeat' });
    const unknown = fit('stretch');
    expect(unknown['background-image']).toBe(`url("${url('a.png')}")`);
    expect(unknown['background-size']).toBeUndefined();
    expect(unknown['background-repeat']).toBeUndefined();
  });

  it('keeps the page background without an image', () => {
    const css = appearanceCss(theme({ dark: { bg: '#000000' } }), 'display', ORIGIN);
    expect(declarations(css, 'display', 'dark')).toEqual({ bg: '#000000' });
  });

  it('shows an image given for one colour scheme in both', () => {
    const logo = url('images/logo.svg');
    const track = url('images/track.jpg');
    const css = appearanceCss(
      theme({
        logo: { light: logo, dark: null },
        background: { light: null, dark: track, fit: 'cover' },
      }),
      'display',
      ORIGIN,
    );
    for (const scheme of ['light', 'dark']) {
      expect(declarations(css, 'display', scheme)).toMatchObject({
        'logo-image': `url("${logo}")`,
        'background-image': `url("${track}")`,
      });
    }
    const both = theme({ logo: { light: url('light.svg'), dark: url('dark.svg') } });
    expect(themeLogo(both, 'dark', ORIGIN)).toBe(url('dark.svg'));
    expect(themeLogo(both, 'light', ORIGIN)).toBe(url('light.svg'));
    expect(themeLogo(theme({ logo: { light: null, dark: logo } }), 'light', ORIGIN)).toBe(logo);
    expect(themeLogo(theme(), 'light', ORIGIN)).toBeNull();
    expect(themeLogo(null, 'light', ORIGIN)).toBeNull();
  });

  it('gives the logo in the interface too', () => {
    const logo = url('images/logo.svg');
    const css = appearanceCss(theme({ logo: { light: logo, dark: null } }), 'interface', ORIGIN);
    expect(declarations(css, 'interface', 'dark')).toEqual({ 'logo-image': `url("${logo}")` });
  });

  it('sets the fonts with a fallback of their kind', () => {
    const css = appearanceCss(
      theme({
        fonts: {
          text: { family: 'Jost', files: [] },
          numbers: {
            family: 'Club Mono',
            files: [{ url: url('mono.woff2'), weight: '400', style: 'normal' }],
          },
          headings: { family: 'serif', files: [] },
        },
      }),
      'interface',
      ORIGIN,
    );
    expect(declarations(css, 'interface', 'light')).toEqual({
      'font-text': '"Jost", system-ui, sans-serif',
      'font-numbers': '"Club Mono", ui-monospace, monospace',
      'font-headings': 'serif',
    });
    expect(declarations(css, 'interface', 'dark')).toEqual(declarations(css, 'interface', 'light'));
  });

  it('declares the theme’s own fonts and the bundled ones every page does not load', () => {
    const css = appearanceCss(
      theme({
        fonts: {
          text: {
            family: 'Club Sans',
            files: [
              { url: url('fonts/club.woff2'), weight: '100 900', style: 'normal' },
              { url: url('fonts/club-italic.ttf'), weight: null, style: 'italic' },
              { url: BLOB, weight: '700', style: null },
            ],
          },
          headings: { family: 'Roboto', files: [] },
          numbers: { family: 'JetBrains Mono', files: [] },
        },
      }),
      'display',
      ORIGIN,
    );
    expect(fontFaces(css)).toEqual([
      { family: '"Club Sans"', src: `url("${url('fonts/club.woff2')}") format("woff2")` },
      { family: '"Club Sans"', src: `url("${url('fonts/club-italic.ttf')}") format("truetype")` },
      { family: '"Club Sans"', src: `url("${BLOB}")` },
      { family: '"Roboto"', src: 'url("/fonts/roboto.woff2") format("woff2")' },
      { family: '"Roboto"', src: 'url("/fonts/roboto-italic.woff2") format("woff2")' },
    ]);
    expect(css).toContain('font-weight: 100 900;');
    expect(css).toContain('font-style: italic;');
    expect(css).toContain('font-display: swap;');
    expect(css).not.toContain('inter-latin');
    expect(css).not.toContain('jetbrains-mono');
  });

  it('declares a bundled font once, also where several slots take it', () => {
    const css = appearanceCss(
      theme({
        fonts: { text: { family: 'Jost', files: [] }, headings: { family: 'Jost', files: [] } },
      }),
      'display',
      ORIGIN,
    );
    expect(fontFaces(css)).toEqual([
      { family: '"Jost"', src: 'url("/fonts/jost.woff2") format("woff2")' },
    ]);
  });

  it('writes no font it may not', () => {
    const css = appearanceCss(
      theme({
        fonts: {
          // A family that would close the quotes, one neither bundled nor
          // with files, and own files from elsewhere.
          text: { family: 'Club"; } body { x: "', files: [] },
          headings: { family: 'Arial', files: [] },
          numbers: {
            family: 'Club Mono',
            files: [
              { url: 'https://fonts.example.org/club.woff2', weight: '400', style: 'normal' },
              { url: url('club.woff2'), weight: '400; } body {', style: 'normal' },
            ],
          },
        },
      }),
      'display',
      ORIGIN,
    );
    expect(css).toBe('');
  });

  it('writes no address outside the allowed ones', () => {
    for (const bad of [
      'https://example.org/logo.svg',
      '//example.org/logo.svg',
      'javascript:alert(1)',
      'data:image/svg+xml,<svg/>',
      '/api/extensions/club/files/logo.svg',
      '/api/extensions/club/files/../../me?v=1',
      '/api/extensions/club/files/.hidden.svg?v=1',
      '/api/extensions/club/files/logo.svg?v=1"); } body { x: url("',
      '/api/me?v=1',
      '/fonts/jost.woff2',
      'blob:https://example.org/0f4c7d36-5b8e-4a3c-9a49-0b8b1de4c2a7',
      `${BLOB}")`,
    ]) {
      expect(isAllowedUrl(bad, ORIGIN), bad).toBe(false);
      const css = appearanceCss(
        theme({
          logo: { light: bad, dark: null },
          background: { light: bad, dark: null, fit: 'cover' },
        }),
        'display',
        ORIGIN,
      );
      expect(css, bad).toBe('');
      expect(themeImage({ light: bad, dark: null }, 'dark', ORIGIN)).toBeNull();
    }
    for (const good of [url('images/logo.svg'), url('a/b/c/d.png'), BLOB]) {
      expect(isAllowedUrl(good, ORIGIN), good).toBe(true);
    }
  });

  it('quotes families and leaves the generic ones as they are', () => {
    expect(familyCss('Club Sans')).toBe('"Club Sans"');
    expect(familyCss('monospace')).toBe('monospace');
    expect(familyCss('Club"Sans')).toBeNull();
  });
});

describe('the background layer of app.css', () => {
  it('lies under the display only', () => {
    const css = readFileSync(new URL('../../app.css', import.meta.url), 'utf8').replace(
      /\/\*[\s\S]*?\*\//g,
      '',
    );
    const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([, , body]) =>
      /var\(--background-(?:image|veil-layer)\b/.test(body),
    );
    expect(rules.length).toBeGreaterThan(0);
    for (const [, selector] of rules) {
      expect(selector.trim()).toBe(":root[data-area='display'] body");
    }
  });
});
