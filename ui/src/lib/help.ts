// Links from the UI to the user handbook, which the service serves under
// `/docs/` (built from `docs/user/`, English only). Every page has a "?"
// link to the handbook page about it, the side menu one to the handbook's
// start; the race views on displays and the guests' sign-up page have none. A page without a page of
// its own in the handbook links to the section about it, or to the closest chapter.
// A page with tabs links to the page or section about the tab open, where
// the handbook has one per tab.

import type { BackupTab } from './backup';
import type { Editor, ExtensionTab, Page, RaceDayTab } from './menu';
import type { TrackTab } from './profiles';
import type { SpeechTab } from './speechSettings';
import type { StatisticsTab } from './statistics';

/** The start of the handbook. */
export const HANDBOOK_URL = '/docs/';

/** The handbook page about updates, which the check for a new version on
 * the service page links to. */
export const UPDATE_PAGE = 'operations/updates.html';

/** What shows a "?" link: a page of race control's app or the page that
 * creates the first administrator. */
export type HelpPlace = Page | 'setup';

/** The handbook page of each place, relative to the handbook's start: the
 * path of its Markdown file in `docs/user/src/` ending in `.html`, and
 * `#<anchor>` of the section about the place where the page covers more. */
export const handbookPages: Record<HelpPlace, string> = {
  race: 'race-control/practice-qualifying-race.html',
  results: 'race-control/results-and-analysis.html',
  records: 'race-control/records-statistics-certificates.html',
  statistics: 'race-control/records-statistics-certificates.html#statistics',
  race_days: 'race-control/series-and-race-days.html',
  log: 'race-control/results-and-analysis.html#event-log-of-a-run',
  analysis: 'race-control/results-and-analysis.html#lap-time-analysis',
  drivers: 'race-control/drivers-cars-teams.html',
  teams: 'race-control/drivers-cars-teams.html#teams',
  cars: 'race-control/drivers-cars-teams.html#cars',
  signups: 'race-control/guest-sign-up.html',
  race_profiles: 'race-control/race-profiles.html',
  slideshow: 'race-control/slide-show.html',
  lap_log: 'race-control/lap-log.html',
  command_log: 'operations/logs.html#race-control-log',
  track_profiles: 'race-control/track-profiles.html',
  osrp_devices: 'operations/hardware/osrp-devices-page.html',
  users: 'operations/users-and-tokens.html',
  api_tokens: 'operations/users-and-tokens.html#api-tokens',
  extensions: 'operations/themes-and-extensions.html',
  track_test: 'operations/hardware.html#test-track-profile',
  connector_test: 'operations/hardware.html#test-connector',
  backup: 'operations/backup-and-restore.html',
  data_import: 'operations/data-import.html',
  service: 'operations/service-and-tray.html#the-service-page',
  login_settings: 'operations/users-and-tokens.html#login-settings',
  browser_settings: 'operations/service-and-tray.html#opening-a-browser-after-the-start',
  network_settings: 'operations/network.html#the-address-for-displays',
  speech_settings: 'race-control/announcements.html',
  result_settings: 'race-control/results-and-analysis.html#the-results--printing-page',
  view_chooser: 'race-control/race-views.html',
  about: 'introduction.html',
  account: 'operations/users-and-tokens.html#logging-in-and-out',
  login: 'operations/users-and-tokens.html#logging-in-and-out',
  setup: 'getting-started/first-race.html',
};

/** The tabs of each place whose "?" link follows the tab open: those of
 * the race days' and the extensions page from their paths, the others' as the page reports them
 * (the track profiles' only while a profile is edited). */
export interface PlaceTabs {
  /** Also the import of a series package. */
  race_days: RaceDayTab | 'series_import';
  extensions: ExtensionTab;
  backup: BackupTab;
  speech_settings: SpeechTab;
  track_profiles: TrackTab;
  statistics: StatisticsTab;
}

/** A tab open on a place of `PlaceTabs`. */
export type HelpTab = { [P in keyof PlaceTabs]: { place: P; tab: PlaceTabs[P] } }[keyof PlaceTabs];

/** The handbook page of each tab, as `handbookPages`; it takes the place
 * of the page's while the tab is open. */
export const tabHandbookPages: { [P in keyof PlaceTabs]: Record<PlaceTabs[P], string> } = {
  race_days: {
    dates: 'race-control/series-and-race-days.html',
    series: 'race-control/series-and-race-days.html#making-a-series',
    plans: 'race-control/series-and-race-days.html#plans',
    series_import: 'race-control/series-at-several-tracks.html#importing',
  },
  extensions: {
    installed: 'operations/themes-and-extensions.html#the-installed-tab',
    themes: 'operations/themes-and-extensions.html#choosing-a-theme',
    certificates: 'operations/certificate-designs.html',
    layouts: 'operations/themes-and-extensions.html#layouts',
    plugins: 'operations/plugins.html',
  },
  backup: {
    auto: 'operations/backup-and-restore.html#automatic-backups',
    download: 'operations/backup-and-restore.html#backing-up-by-hand',
    restore: 'operations/backup-and-restore.html#restoring-a-backup',
  },
  speech_settings: {
    general: 'race-control/announcements.html#who-speaks',
    events: 'race-control/announcements.html#which-events',
    pronunciation: 'race-control/announcements.html#pronunciation',
    install: 'race-control/announcements.html#installing-voices',
    test: 'race-control/announcements.html#testing',
  },
  track_profiles: {
    general: 'race-control/track-profiles.html#general',
    devices: 'race-control/track-profiles.html#devices',
    lanes: 'race-control/track-profiles.html#lanes',
    buttons: 'race-control/track-profiles.html#buttons',
    lights: 'race-control/track-profiles.html#start-lights',
  },
  statistics: {
    drivers: 'race-control/records-statistics-certificates.html#drivers-cars-and-teams',
    cars: 'race-control/records-statistics-certificates.html#drivers-cars-and-teams',
    compare: 'race-control/records-statistics-certificates.html#comparing-two-drivers',
    activity: 'race-control/records-statistics-certificates.html#activity',
  },
};

/** What the page of series and race days shows, for its "?" link: its
 * `tab`, or the import of a series package (`editor` of the tab Series). */
export function raceDaysHelp(tab: RaceDayTab, editor: Editor | null): HelpTab {
  const importing = tab === 'series' && editor?.kind === 'import';
  return { place: 'race_days', tab: importing ? 'series_import' : tab };
}

/** The address of the handbook page about `place`, with `open` the tab
 * open on it (one of another place changes nothing). */
export function handbookUrl(place: HelpPlace, open?: HelpTab | null): string {
  const tabs: Record<string, string> | undefined = open ? tabHandbookPages[open.place] : undefined;
  const link = open?.place === place ? tabs?.[open.tab] : undefined;
  return `${HANDBOOK_URL}${link ?? handbookPages[place]}`;
}
