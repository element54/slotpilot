import { describe, expect, it } from 'vitest';
import summary from '../../../docs/user/src/SUMMARY.md?raw';
import {
  HANDBOOK_URL,
  UPDATE_PAGE,
  handbookUrl,
  handbookPages,
  raceDaysHelp,
  tabHandbookPages,
  type HelpPlace,
} from './help';
import { translate } from './i18n';
import { BACKUP_TABS } from './backup';
import { extensionTabs, pages } from './menu';
import { speechTabs } from './speechSettings';
import { statisticsTabs } from './statistics';
import { viewEntries } from './views/directory';
import type { Route } from './views/route';

/** The pages of the built handbook, from the links of its table of
 * contents: `race-control/track-profiles.md` is built to
 * `race-control/track-profiles.html`. */
function bookPages(toc: string): Set<string> {
  const links = [...toc.matchAll(/\]\(([^)\s]+\.md)\)/g)].map((match) => match[1]);
  return new Set(links.map((link) => link.replace(/^\.\//, '').replace(/\.md$/, '.html')));
}

/** The Markdown of every handbook page, by its built path:
 * `race-control/track-profiles.md` under `race-control/track-profiles.html`. */
const markdown: Record<string, string> = Object.fromEntries(
  Object.entries(
    import.meta.glob<string>('../../../docs/user/src/**/*.md', {
      query: '?raw',
      import: 'default',
      eager: true,
    }),
  ).map(([path, text]) => [
    path.replace('../../../docs/user/src/', '').replace(/\.md$/, '.html'),
    text,
  ]),
);

/** The anchor mdBook gives a heading: its text without Markdown, in lower
 * case, spaces as `-`, only letters, digits, `-` and `_` kept. */
function headingAnchor(heading: string): string {
  const text = heading
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[`*]/g, '')
    .trim();
  return [...text.toLowerCase()]
    .map((ch) => (/\s/.test(ch) ? '-' : ch))
    .filter((ch) => /[\p{L}\p{N}_-]/u.test(ch))
    .join('');
}

/** The anchors of a page's headings, outside code blocks; a repeated one
 * gets `-1`, `-2`, … as mdBook does. */
function headingAnchors(page: string): Set<string> {
  const anchors = new Set<string>();
  let inCode = false;
  for (const line of page.split('\n')) {
    if (line.startsWith('```')) inCode = !inCode;
    const heading = !inCode && /^#{1,6}\s+(.*)$/.exec(line);
    if (!heading) continue;
    const anchor = headingAnchor(heading[1]);
    let unique = anchor;
    for (let n = 1; anchors.has(unique); n++) unique = `${anchor}-${n}`;
    anchors.add(unique);
  }
  return anchors;
}

/** Every link of `help.ts`, named by its place, and by `<place>/<tab>`
 * for the tabs of a page. */
const allLinks: [string, string][] = [
  ...Object.entries(handbookPages),
  ['service/update', UPDATE_PAGE],
  ...Object.entries(tabHandbookPages).flatMap(([place, tabs]) =>
    Object.entries(tabs).map(([tab, link]): [string, string] => [`${place}/${tab}`, link]),
  ),
];

/** What each kind of route of `main.ts` shows: the places with a "?" link,
 * or `none` for a race view on a display, the guests' sign-up page and the
 * sample page of the interface, which have no link. Typed by every kind of route, so a new one has to be
 * added here. */
const routes: Record<Route['page'], readonly HelpPlace[] | 'none'> = {
  control: pages,
  chooser: ['view_chooser'],
  signup: 'none',
  view: 'none',
  preset: 'none',
  'design-sample': 'none',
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
    for (const [place, link] of allLinks) {
      const page = link.split('#')[0];
      expect(found.has(page), `${place} → ${page}`).toBe(true);
    }
  });

  it('derives the anchors of headings as mdBook does', () => {
    expect(headingAnchor("Race control's buttons")).toBe('race-controls-buttons');
    expect(headingAnchor('Start/finish and **the** `grid`')).toBe('startfinish-and-the-grid');
    expect(headingAnchor('[Track power](x.md) relays')).toBe('track-power-relays');
    expect([...headingAnchors('# A\n## B\n```\n# not a heading\n```\n## B')]).toEqual([
      'a',
      'b',
      'b-1',
    ]);
  });

  it('links only to sections the handbook pages have', () => {
    const withSection = allLinks.filter(([, link]) => link.includes('#'));
    expect(withSection.length).toBeGreaterThan(0);
    for (const [place, link] of withSection) {
      const [page, anchor] = link.split('#');
      expect(markdown[page], `${place} → ${page}`).toBeDefined();
      expect([...headingAnchors(markdown[page])], `${place} → ${link}`).toContain(anchor);
    }
  });

  it('links the pages that share a handbook page to their sections', () => {
    expect(handbookUrl('log')).toBe(
      '/docs/race-control/results-and-analysis.html#event-log-of-a-run',
    );
    expect(handbookUrl('connector_test')).toBe('/docs/operations/hardware.html#test-connector');
  });

  it('gives no handbook page to the race views, the guest sign-up and the sample page', () => {
    const places = Object.keys(handbookPages);
    const without = Object.entries(routes).filter(([, shows]) => shows === 'none');
    expect(without.map(([route]) => route).sort()).toEqual([
      'design-sample',
      'preset',
      'signup',
      'view',
    ]);
    for (const [route] of without) expect(places).not.toContain(route);
    for (const entry of viewEntries())
      for (const name of [entry.id, ...entry.aliases]) expect(places).not.toContain(name);
  });

  it("links the extensions page to the open tab's page or section", () => {
    expect(
      extensionTabs.map((tab) => handbookUrl('extensions', { place: 'extensions', tab })),
    ).toEqual([
      '/docs/operations/themes-and-extensions.html#the-installed-tab',
      '/docs/operations/themes-and-extensions.html#choosing-a-theme',
      '/docs/operations/certificate-designs.html',
      '/docs/operations/themes-and-extensions.html#layouts',
      '/docs/operations/plugins.html',
    ]);
  });

  it('links the import of a series package to its section', () => {
    const link = (...open: Parameters<typeof raceDaysHelp>) =>
      handbookUrl('race_days', raceDaysHelp(...open));
    const importing = '/docs/race-control/series-at-several-tracks.html#importing';
    expect(link('series', { kind: 'import', id: 'new' })).toBe(importing);
    expect(link('series', { kind: 'import', id: '3' })).toBe(importing);
    // Everything else has the link of its tab.
    const own = '/docs/race-control/series-and-race-days.html';
    expect(link('series', null)).toBe(`${own}#making-a-series`);
    expect(link('series', { kind: 'view', id: '3' })).toBe(`${own}#making-a-series`);
    expect(link('series', { kind: 'edit', id: '3' })).toBe(`${own}#making-a-series`);
    expect(link('dates', { kind: 'view', id: '3' })).toBe(own);
  });

  it("links the backup page to the open tab's section", () => {
    expect(BACKUP_TABS.map((tab) => handbookUrl('backup', { place: 'backup', tab }))).toEqual([
      '/docs/operations/backup-and-restore.html#automatic-backups',
      '/docs/operations/backup-and-restore.html#backing-up-by-hand',
      '/docs/operations/backup-and-restore.html#restoring-a-backup',
    ]);
  });

  it("links the speech settings to the open tab's section", () => {
    const place = 'speech_settings';
    expect(speechTabs.map((tab) => handbookUrl(place, { place, tab }))).toEqual([
      '/docs/race-control/announcements.html#who-speaks',
      '/docs/race-control/announcements.html#which-events',
      '/docs/race-control/announcements.html#pronunciation',
      '/docs/race-control/announcements.html#installing-voices',
      '/docs/race-control/announcements.html#testing',
    ]);
  });

  it("links the track profile editor to the open tab's section", () => {
    const place = 'track_profiles';
    const tabs = ['general', 'devices', 'lanes', 'buttons', 'lights'] as const;
    expect(Object.keys(tabHandbookPages[place]).sort()).toEqual([...tabs].sort());
    expect(tabs.map((tab) => handbookUrl(place, { place, tab }))).toEqual([
      '/docs/race-control/track-profiles.html#general',
      '/docs/race-control/track-profiles.html#devices',
      '/docs/race-control/track-profiles.html#lanes',
      '/docs/race-control/track-profiles.html#buttons',
      '/docs/race-control/track-profiles.html#start-lights',
    ]);
  });

  it("links the statistics to the open tab's section", () => {
    const place = 'statistics';
    expect(statisticsTabs.map((tab) => handbookUrl(place, { place, tab }))).toEqual([
      '/docs/race-control/records-statistics-certificates.html#drivers-cars-and-teams',
      '/docs/race-control/records-statistics-certificates.html#drivers-cars-and-teams',
      '/docs/race-control/records-statistics-certificates.html#comparing-two-drivers',
      '/docs/race-control/records-statistics-certificates.html#activity',
    ]);
  });

  it("links a page as a whole without a tab open, or with another page's", () => {
    expect(handbookUrl('extensions')).toBe('/docs/operations/themes-and-extensions.html');
    expect(handbookUrl('track_profiles', null)).toBe('/docs/race-control/track-profiles.html');
    expect(handbookUrl('users', { place: 'extensions', tab: 'plugins' })).toBe(
      '/docs/operations/users-and-tokens.html',
    );
    // The track profile editor's General tab is not the speech settings'.
    expect(handbookUrl('track_profiles', { place: 'speech_settings', tab: 'general' })).toBe(
      '/docs/race-control/track-profiles.html',
    );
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
