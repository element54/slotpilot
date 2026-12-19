// The language and colour scheme a page starts with, from what this browser
// saved (`localStorage`) or else its own settings, and showing the page in
// them; and the area of the page, which `<html>` names before it mounts.

import { detectLanguage, type Language } from './i18n';
import { initialScheme, type ColorScheme } from './theme';
import type { Route } from './views/route';

/** Where a page belongs: `display`, what a screen shows to the room (the
 * race views and what covers them), or `interface`, every other page. The
 * style's base values and, later, the theme chosen differ per area. */
export type Area = 'display' | 'interface';

/** This browser's language: the saved choice, else its own. */
export function browserLanguage(): Language {
  return detectLanguage(localStorage.getItem('language'), navigator.languages);
}

/** This browser's colour scheme: the saved choice, else the system's. */
export function browserScheme(): ColorScheme {
  return initialScheme(
    localStorage.getItem('theme'),
    window.matchMedia('(prefers-color-scheme: dark)').matches,
  );
}

/** Shows the page in `language` and `scheme`. */
export function showPageIn(language: Language, scheme: ColorScheme): void {
  document.documentElement.lang = language;
  document.documentElement.dataset.theme = scheme;
}

/** The area of the page `route` opens, by its kind, not by its address: a
 * race view and a preset are the display, also a view that may be a
 * package's until the page has the views of packages; the chooser
 * (`/view`, also with a view no package can have), the sample page of the
 * interface (`/design-sample`) and every other page are the interface. */
export function areaOf(route: Route): Area {
  return route.page === 'view' || route.page === 'preset' ? 'display' : 'interface';
}

/** Names on `<html>` the area of the page `route` opens and the colour
 * scheme it starts in: a race view's or the sample page's link's own, else
 * this browser's. Runs
 * before the page mounts, so that the style of its area and scheme applies
 * from the first frame; the page keeps the scheme current from then on. */
export function prepareDocument(route: Route): void {
  const root = document.documentElement;
  root.dataset.area = areaOf(route);
  const linked =
    route.page === 'view'
      ? route.settings.mode
      : route.page === 'design-sample'
        ? route.mode
        : null;
  root.dataset.theme = linked ?? browserScheme();
}
