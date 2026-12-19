import { afterEach, describe, expect, it, vi } from 'vitest';
import { areaOf, browserLanguage, browserScheme, prepareDocument, showPageIn } from './look';
import { parseRoute } from './views/route';

function browser(saved: Record<string, string>, languages: string[], dark: boolean) {
  vi.stubGlobal('localStorage', { getItem: (key: string) => saved[key] ?? null });
  vi.stubGlobal('navigator', { languages });
  vi.stubGlobal('window', {
    matchMedia: (query: string) => ({ matches: dark && query === '(prefers-color-scheme: dark)' }),
  });
}

/** A stand-in for `<html>`, the only part of the document these touch. */
function page() {
  const root = { lang: '', dataset: {} as Record<string, string> };
  vi.stubGlobal('document', { documentElement: root });
  return root;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('browserLanguage', () => {
  it('takes the saved choice, else the browser language', () => {
    browser({ language: 'en' }, ['de-DE'], false);
    expect(browserLanguage()).toBe('en');
    browser({}, ['fr-FR', 'de-AT'], false);
    expect(browserLanguage()).toBe('de');
  });
});

describe('browserScheme', () => {
  it('takes the saved choice, else the system', () => {
    browser({ theme: 'light' }, [], true);
    expect(browserScheme()).toBe('light');
    browser({}, [], true);
    expect(browserScheme()).toBe('dark');
    browser({}, [], false);
    expect(browserScheme()).toBe('light');
  });
});

describe('showPageIn', () => {
  it('sets the language and colour scheme of the page', () => {
    const root = page();
    showPageIn('de', 'dark');
    expect(root.lang).toBe('de');
    expect(root.dataset.theme).toBe('dark');
  });
});

describe('areaOf', () => {
  const area = (address: string) => {
    const url = new URL(address, 'http://localhost');
    return areaOf(parseRoute(url.pathname, url.search));
  };

  it('puts race views and presets in the display', () => {
    expect(area('/view/tv')).toBe('display');
    expect(area('/view/tv?mode=dark&lanes=1,2')).toBe('display');
    expect(area('/preset/x')).toBe('display');
    // One that may be a package's, until the page has the views of packages.
    expect(area('/view/club/tv')).toBe('display');
  });

  it('puts every other page in the interface', () => {
    expect(area('/view')).toBe('interface');
    expect(area('/view/Unknown')).toBe('interface');
    expect(area('/view/slotpilot-neon')).toBe('interface');
    expect(area('/signup')).toBe('interface');
    expect(area('/design-sample')).toBe('interface');
    expect(area('/design-sample?mode=dark')).toBe('interface');
    expect(area('/results')).toBe('interface');
    expect(area('/')).toBe('interface');
  });
});

describe('prepareDocument', () => {
  it('names the area and the colour scheme of the link', () => {
    browser({ theme: 'light' }, [], false);
    const root = page();
    prepareDocument(parseRoute('/view/tv', '?mode=dark'));
    expect(root.dataset.area).toBe('display');
    expect(root.dataset.theme).toBe('dark');
  });

  it("takes this browser's colour scheme for an old link's theme=dark", () => {
    browser({ theme: 'light' }, [], false);
    const root = page();
    prepareDocument(parseRoute('/view/tv', '?theme=dark'));
    expect(root.dataset.theme).toBe('light');
  });

  it("takes this browser's colour scheme where the link names none", () => {
    browser({}, [], true);
    const root = page();
    prepareDocument(parseRoute('/view/tv', ''));
    expect(root.dataset.area).toBe('display');
    expect(root.dataset.theme).toBe('dark');
  });

  it("gives the interface this browser's colour scheme", () => {
    browser({ theme: 'light' }, [], true);
    const root = page();
    prepareDocument(parseRoute('/', ''));
    expect(root.dataset.area).toBe('interface');
    expect(root.dataset.theme).toBe('light');
  });

  it("gives the sample page of the interface its link's colour scheme", () => {
    browser({ theme: 'light' }, [], false);
    const root = page();
    prepareDocument(parseRoute('/design-sample', '?mode=dark'));
    expect(root.dataset.area).toBe('interface');
    expect(root.dataset.theme).toBe('dark');
    prepareDocument(parseRoute('/design-sample', ''));
    expect(root.dataset.theme).toBe('light');
  });

  it("gives the chooser this browser's colour scheme, not the link's", () => {
    browser({ theme: 'light' }, [], false);
    const root = page();
    prepareDocument(parseRoute('/view', '?mode=dark'));
    expect(root.dataset.area).toBe('interface');
    expect(root.dataset.theme).toBe('light');
  });
});
