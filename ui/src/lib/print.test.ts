/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { printInLight } from './print';

/** A window to send print events to and a document whose `<html>`
 * starts with the colour scheme `theme` (`undefined`: none set). */
function page(theme?: string) {
  const win = new EventTarget();
  const dataset: DOMStringMap = theme === undefined ? {} : { theme };
  const doc = { documentElement: { dataset } };
  const print = (event: 'beforeprint' | 'afterprint') => win.dispatchEvent(new Event(event));
  return { win, doc, dataset, print };
}

describe('printInLight', () => {
  it('prints in the light colour scheme and shows the dark one again after', () => {
    const { win, doc, dataset, print } = page('dark');
    printInLight(win, doc);
    print('beforeprint');
    expect(dataset.theme).toBe('light');
    print('afterprint');
    expect(dataset.theme).toBe('dark');
  });

  it('leaves the light colour scheme as it is', () => {
    const { win, doc, dataset, print } = page('light');
    printInLight(win, doc);
    print('beforeprint');
    expect(dataset.theme).toBe('light');
    print('afterprint');
    expect(dataset.theme).toBe('light');
  });

  it('removes the colour scheme again after printing when none was set', () => {
    const { win, doc, dataset, print } = page();
    printInLight(win, doc);
    print('beforeprint');
    expect(dataset.theme).toBe('light');
    print('afterprint');
    expect('theme' in dataset).toBe(false);
  });

  it('keeps the screen scheme when a second print starts before the first ended', () => {
    const { win, doc, dataset, print } = page('dark');
    printInLight(win, doc);
    print('beforeprint');
    print('beforeprint');
    print('afterprint');
    expect(dataset.theme).toBe('dark');
  });

  it('changes nothing after printing without a print before', () => {
    const { win, doc, dataset, print } = page('dark');
    printInLight(win, doc);
    print('afterprint');
    expect(dataset.theme).toBe('dark');
  });

  it('acts once when installed twice', () => {
    const { win, doc, dataset, print } = page('dark');
    printInLight(win, doc);
    printInLight(win, doc);
    print('beforeprint');
    print('afterprint');
    expect(dataset.theme).toBe('dark');
    print('beforeprint');
    expect(dataset.theme).toBe('light');
  });
});

/** The components, which leave printing in light to `printInLight`. */
const components = import.meta.glob<string>('../**/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
});

describe('the components', () => {
  it('are found', () => {
    expect(Object.keys(components).length).toBeGreaterThan(50);
  });

  it('do not handle printing themselves; main.ts prints every page in light', () => {
    const handling = Object.entries(components)
      .filter(([, source]) => /\bon(before|after)print\b|['"](before|after)print['"]/.test(source))
      .map(([path]) => path);
    expect(handling).toEqual([]);
  });
});

/** The style rules inside the `@media print` blocks of a stylesheet:
 * selectors and body. */
function printRules(css: string): { selectors: string[]; body: string }[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const rules: { selectors: string[]; body: string }[] = [];
  for (const media of text.matchAll(/@media\s+print\s*\{/g)) {
    let depth = 1;
    let start = media.index + media[0].length;
    for (let i = start; i < text.length && depth > 0; i += 1) {
      if (text[i] === '{') {
        if (depth === 1) {
          const end = text.indexOf('}', i);
          const selectors = text.slice(start, i).split(',');
          rules.push({ selectors: selectors.map((s) => s.trim()), body: text.slice(i + 1, end) });
          i = end;
          start = end + 1;
        } else depth += 1;
      } else if (text[i] === '}') depth -= 1;
    }
  }
  return rules;
}

describe('paper', () => {
  const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
  const hidden = printRules(css)
    .filter(({ body }) => /display:\s*none\s*!important/.test(body))
    .flatMap(({ selectors }) => selectors);

  it('leaves out buttons with only an icon (to edit, remove, unassign …)', () => {
    expect(hidden).toEqual(expect.arrayContaining(['.no-print', 'button.icon-only']));
    expect(hidden).toContain('.button.icon-only');
  });

  it('leaves out what floats over the page or belongs to a race under way', () => {
    expect(hidden).toEqual(
      expect.arrayContaining([
        'header',
        '.notice',
        '.notices',
        'nav.controls',
        '.replay-panel',
        'dialog',
        '.help-tip-box',
        '.combo-list',
      ]),
    );
    // The names are those the app gives them.
    const app = components['../App.svelte'];
    expect(app).toContain('<ol class="notices {place}"');
    expect(app).toContain('<nav class="controls"');
    expect(app).toContain('class="panel replay-panel"');
  });
});
