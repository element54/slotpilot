import { afterEach, describe, expect, it, vi } from 'vitest';
import { browserLanguage, browserTheme, showPageIn } from './look';

function browser(saved: Record<string, string>, languages: string[], dark: boolean) {
  vi.stubGlobal('localStorage', { getItem: (key: string) => saved[key] ?? null });
  vi.stubGlobal('navigator', { languages });
  vi.stubGlobal('window', {
    matchMedia: (query: string) => ({ matches: dark && query === '(prefers-color-scheme: dark)' }),
  });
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

describe('browserTheme', () => {
  it('takes the saved choice, else the system', () => {
    browser({ theme: 'light' }, [], true);
    expect(browserTheme()).toBe('light');
    browser({}, [], true);
    expect(browserTheme()).toBe('dark');
    browser({}, [], false);
    expect(browserTheme()).toBe('light');
  });
});

describe('showPageIn', () => {
  it('sets the language and theme of the page', () => {
    const root = { lang: '', dataset: {} as Record<string, string> };
    vi.stubGlobal('document', { documentElement: root });
    showPageIn('de', 'dark');
    expect(root.lang).toBe('de');
    expect(root.dataset.theme).toBe('dark');
  });
});
