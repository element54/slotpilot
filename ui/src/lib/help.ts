// Links from the UI to the user handbook, which the service serves under
// `/docs/` (built from `docs/user/`, English only). Every page has a "?"
// link to the handbook page about it, the side menu one to the handbook's
// start; the race views on displays and the guests' sign-up page have none. A page without a page of
// its own in the handbook links to the section about it, or to the closest chapter.

import type { Page } from './menu';

/** The start of the handbook. */
export const HANDBOOK_URL = '/docs/';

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
  series: 'race-control/series.html',
  evenings: 'race-control/race-evenings.html',
  log: 'race-control/results-and-analysis.html#event-log-of-a-run',
  analysis: 'race-control/results-and-analysis.html#lap-time-analysis',
  drivers: 'race-control/drivers-cars-teams.html',
  teams: 'race-control/drivers-cars-teams.html#teams',
  cars: 'race-control/drivers-cars-teams.html#cars',
  signups: 'race-control/guest-sign-up.html',
  race_profiles: 'race-control/race-profiles.html',
  slideshow: 'race-control/slide-show.html',
  command_log: 'operations/logs.html#race-control-log',
  track_profiles: 'race-control/track-profiles.html',
  osrp_devices: 'operations/hardware/osrp-devices-page.html',
  users: 'operations/users-and-tokens.html',
  api_tokens: 'operations/users-and-tokens.html#api-tokens',
  extensions: 'operations/themes-and-extensions.html',
  track_test: 'operations/hardware.html#test-track-profile',
  connector_test: 'operations/hardware.html#test-connector',
  backup: 'operations/backup-and-restore.html',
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

/** The address of the handbook page about `place`. */
export function handbookUrl(place: HelpPlace): string {
  return `${HANDBOOK_URL}${handbookPages[place]}`;
}
