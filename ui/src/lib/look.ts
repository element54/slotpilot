// The language and theme a page starts with, from what this browser saved
// (`localStorage`) or else its own settings, and showing the page in them.

import { detectLanguage, type Language } from './i18n';
import { initialTheme, type Theme } from './theme';

/** This browser's language: the saved choice, else its own. */
export function browserLanguage(): Language {
  return detectLanguage(localStorage.getItem('language'), navigator.languages);
}

/** This browser's theme: the saved choice, else the system's. */
export function browserTheme(): Theme {
  return initialTheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
}

/** Shows the page in `language` and `theme`. */
export function showPageIn(language: Language, theme: Theme): void {
  document.documentElement.lang = language;
  document.documentElement.dataset.theme = theme;
}
