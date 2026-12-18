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
