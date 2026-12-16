import { describe, expect, it } from 'vitest';
import summary from '../../../docs/user/src/SUMMARY.md?raw';
import { HANDBOOK_URL, handbookUrl, handbookPages, type HelpPlace } from './help';
import { translate } from './i18n';
import { pages } from './menu';
import { designs, type Route } from './views/route';

/** The pages of the built handbook, from the links of its table of
 * contents: `race-control/track-profiles.md` is built to
 * `race-control/track-profiles.html`. */
function bookPages(toc: string): Set<string> {
  const links = [...toc.matchAll(/\]\(([^)\s]+\.md)\)/g)].map((match) => match[1]);
  return new Set(links.map((link) => link.replace(/^\.\//, '').replace(/\.md$/, '.html')));
}

/** What each kind of route of `main.ts` shows: the places with a "?" link,
 * or `none` for a race view on a display and the guests' sign-up page,
 * which have no link. Typed by every kind of route, so a new one has to be
 * added here. */
const routes: Record<Route['page'], readonly HelpPlace[] | 'none'> = {
  control: pages,
  chooser: ['view_chooser'],
  signup: 'none',
  view: 'none',
  preset: 'none',
};

describe('handbook links', () => {
  it('reads the pages of the handbook from its table of contents', () => {
    const found = bookPages(summary);
    expect(found).toContain('introduction.html');
    expect(found).toContain('race-control/track-profiles.html');
    expect(found).toContain('operations/hardware/osrp.html');
  });

  it('maps every route but the race views and the guest sign-up to a handbook page', () => {
    for (const [route, places] of Object.entries(routes)) {
      if (places === 'none') continue;
      for (const place of places) {
        expect(handbookPages[place], `${route}: ${place}`).toBeDefined();
      }
    }
    expect(handbookPages.setup).toBeDefined();
  });

  it('maps only to pages the handbook has', () => {
    const found = bookPages(summary);
    for (const [place, page] of Object.entries(handbookPages)) {
      expect(found.has(page), `${place} → ${page}`).toBe(true);
    }
  });

  it('gives no handbook page to the race views and the guest sign-up', () => {
    const places = Object.keys(handbookPages);
    const without = Object.entries(routes).filter(([, shows]) => shows === 'none');
    expect(without.map(([route]) => route).sort()).toEqual(['preset', 'signup', 'view']);
    for (const [route] of without) expect(places).not.toContain(route);
    for (const design of designs) expect(places).not.toContain(design);
  });

  it("keeps the link on race control's sign-up desk", () => {
    expect(handbookUrl('signups')).toBe('/docs/race-control/guest-sign-up.html');
  });

  it('gives race profiles a page of their own', () => {
    expect(handbookUrl('race_profiles')).toBe('/docs/race-control/race-profiles.html');
  });

  it('opens the page under the handbook', () => {
    expect(HANDBOOK_URL).toBe('/docs/');
    expect(handbookUrl('track_profiles')).toBe('/docs/race-control/track-profiles.html');
    expect(handbookUrl('about')).toBe('/docs/introduction.html');
  });

  it('names the handbook in both languages', () => {
    expect(translate('en', 'nav.handbook')).toBe('Handbook');
    expect(translate('de', 'nav.handbook')).toBe('Handbuch');
  });
});
