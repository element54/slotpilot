// Looks at the pages of the UI at common screen sizes: takes a picture of
// each and checks that nothing sticks out, is cut off, covered or too small
// for a finger. Run by hand, never in CI (see "Checking the screen sizes" in
// `docs/development/building.md`):
//
//   pnpm sizecheck <folder>          every page
//   pnpm sizecheck <folder> B,A      only the pages of these tiers
//
// Which pages there are, at which sizes and what each has to do there is in
// `sizecheck-lib.ts`, the checks are in `sizecheck-page.js`. A run builds the
// UI and the service's debug binary, starts the service on a free port with
// a fresh data folder in the system's temporary folder and seeds it over the
// HTTP API with an invented club: long names, a race on six lanes, a race in
// heats, a race evening and a series, driven on the simulator. Then it goes
// through the phases of a race and opens each page in the browser at each
// size, in German, whose texts are the longer ones. It writes the pictures,
// `report.md` and `report.json` into the folder and ends with code 0 also
// with findings: they are for a person to judge; with code 1 if a page could
// not be taken.

import { spawnSync, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { isAbsolute, join, relative, resolve } from 'node:path';
import {
  chromium,
  type APIRequestContext,
  type Browser,
  type BrowserContext,
  type Page,
} from 'playwright';
import {
  buildServer,
  call,
  command,
  fail,
  findBrowser,
  freePort,
  logIn,
  newDataDir,
  removeDataDir,
  repoDir,
  setUpAdministrator,
  sleep,
  startServer,
  stopServer,
  uiDir,
  waitForServer,
} from './service.ts';
import { drive, RaceWatch, type Car, type DriveOptions } from './race.ts';
import { activityYear } from './screenshotActivity.ts';
import {
  crowds,
  fillPath,
  mergeFindings,
  pageNumbers,
  parseTiers,
  phases,
  reach,
  reportText,
  severities,
  shotsOf,
  sizeName,
  tells,
  tucked,
  type Failed,
  type Measured,
  type Phase,
  type RawFinding,
  type Seed,
  type Shot,
  type Tier,
} from './sizecheck-lib.ts';

const password = randomUUID();
const adminName = 'verwaltung';
const marshalName = 'Rennleitung Clubheim Oberbergheim';
/** How many pages are open at the same time. */
const jobs = Number(process.env.SLOTPILOT_SIZECHECK_JOBS ?? 4) || 4;
const checkScript = readFileSync(new URL('./sizecheck-page.js', import.meta.url), 'utf8');

// ---------------------------------------------------------------------------
// The club

const drivers = [
  {
    first_name: 'Maximilian-Alexander',
    last_name: 'von Hohenstein-Wittelsbach',
    short_name: 'MHW',
  },
  { first_name: 'Anna-Katharina', last_name: 'Schulze-Niederstetten', short_name: 'AKS' },
  { first_name: 'Wolfgang', last_name: 'Oberhuber-Kirchmayer', short_name: 'WOK' },
  { first_name: 'Tom', last_name: 'Li', short_name: 'TLI' },
  { first_name: 'Jean-Pierre', last_name: 'Vandenbroucke-Lacroix', short_name: 'JPV' },
  { first_name: 'Elif', last_name: 'Yılmazoğlu', short_name: 'EYI' },
  { first_name: 'Sebastian', last_name: 'Brandstätter', short_name: 'SBR' },
  { first_name: 'Bernadette', last_name: 'Donaudampfschifffahrt', short_name: 'BDO' },
];

const cars = [
  'Blauer Blitz Langheck Evolution II',
  'Roter Komet',
  'Grüne Hornisse Nachtrennen-Sonderedition',
  'Gelber Pfeil',
  'Silberfuchs Prototyp mit Heckflosse',
  'Orkan',
  'Weiße Wolke Gruppe 5 Breitbau',
  'Schwarzer Peter',
].map((name, i) => ({
  name,
  maker: i % 2 === 0 ? 'Acme Slotracing Manufaktur' : 'Rapido',
  model: i % 2 === 0 ? 'GT3 Coupé Langstrecke' : 'Tourenwagen 2000',
  class: i % 2 === 0 ? 'Langstrecken-GT' : 'Tourenwagen',
  scale: 32,
}));

const sixLanes = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Clubheim Großbahn Nordschleife',
  grid: 'past_line',
  devices: [{ id: 'simulator', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
  lanes: ['#ef4444', '#3b82f6', '#22c55e', '#eab308', '#a855f7', '#f97316'].map((color, i) => ({
    color,
    min_lap_s: 1,
    length_cm: 2250 + 40 * i,
  })),
};

/** The lap times on the simulator, by lane. */
const paces = [1700, 1800, 1850, 1900, 1950, 2050];
const field = (lanes: number, slower = 0): Car[] =>
  paces.slice(0, lanes).map((pace, lane) => ({ lane, lapMs: pace + slower }));
const LANES = sixLanes.lanes.length;

/** What the phases of a race need. */
interface Club {
  api: APIRequestContext;
  watch: RaceWatch;
  driverIds: number[];
  carIds: number[];
  /** Race profiles: the long race and the one in heats. */
  longRace: string;
  heatsRace: string;
}

async function backToSetup({ api, watch }: Pick<Club, 'api' | 'watch'>) {
  await watch.until('the run to end', (s) => s.state === 'over');
  // Until the result is saved.
  await sleep(1000);
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');
}

async function raceProfile(api: APIRequestContext, changes: Record<string, unknown>) {
  const races = await call<{ id: string; profile: Record<string, unknown> }[]>(
    api,
    'GET',
    '/api/races',
  );
  const base = races.find((race) => race.id === 'laps-10');
  if (base === undefined) return fail('The default race profile "laps-10" is missing.');
  const profile = { ...base.profile, ...changes };
  return (await call<{ id: string }>(api, 'POST', '/api/races', profile)).id;
}

/** Puts a driver with a car on each lane; a team of two on the second. */
async function takeLanes(club: Pick<Club, 'api' | 'driverIds' | 'carIds'>, team: number | null) {
  // Nobody of a race before waits beside them.
  await command(club.api, { type: 'set_entrants', entrants: [] });
  for (let lane = 0; lane < LANES; lane++) {
    const inTeam = lane === 1 && team !== null;
    await command(club.api, {
      type: 'assign_lane',
      lane,
      driver: club.driverIds[lane],
      car: club.carIds[lane],
      team: inTeam ? team : null,
      co_drivers: inTeam ? [club.driverIds[6]] : [],
    });
  }
}

async function newestResult(api: APIRequestContext, kind: string): Promise<number> {
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const found = results.find((result) => result.kind === kind);
  return found === undefined ? fail(`No saved result of kind ${kind}.`) : found.id;
}

/** Seeds the club and drives its races; what the addresses need. */
async function seedClub(api: APIRequestContext, watch: RaceWatch) {
  await setUpAdministrator(api, adminName, password);
  const user = await call<{ id: number }>(api, 'POST', '/api/users', {
    name: marshalName,
    password,
    role: 'race_control',
  });
  const create = async (path: string, items: unknown[]) => {
    const ids: number[] = [];
    for (const item of items) ids.push((await call<{ id: number }>(api, 'POST', path, item)).id);
    return ids;
  };
  const driverIds = await create('/api/drivers', drivers);
  const carIds = await create('/api/cars', cars);
  const [team] = await create('/api/teams', [
    {
      name: 'Rennsportgemeinschaft Oberbergheim',
      short_name: 'RSG',
      members: [driverIds[1], driverIds[6]],
    },
    { name: 'Nachteulen', short_name: 'EUL', members: [driverIds[3], driverIds[7]] },
  ]);
  const track = await call<{ id: string }>(api, 'POST', '/api/tracks', sixLanes);
  await command(api, { type: 'select_track', id: track.id });

  const fuel = {
    consumption_per_lap: 6,
    delay_s: 0.5,
    refuel: { mode: 'rate', per_second: 40 },
    empty_tank: { mode: 'penalty', penalty_s: 1 },
  };
  const tires = { wear_per_lap: 4, change_s: 2 };
  const penalties = {
    catalog: [
      { name: 'Abkürzen über den Seitenstreifen', penalty: { kind: 'time', time_s: 5 } },
      { name: 'Abdrängen', penalty: { kind: 'laps', laps: 1 } },
      { name: 'Unsichere Boxenausfahrt', penalty: { kind: 'stop_and_go' } },
    ],
  };
  const clubRace = await raceProfile(api, {
    name: 'Clubmeisterschaft Sprint mit Tanken und Reifen',
    mode: { kind: 'laps', laps: 14 },
    fuel,
    tires,
    penalties,
  });
  const longRace = await raceProfile(api, {
    name: 'Langstrecke',
    mode: { kind: 'laps', laps: 2000 },
    fuel,
    tires,
    penalties,
  });
  const eveningRace = await raceProfile(api, {
    name: 'Vereinsabend',
    mode: { kind: 'laps', laps: 4 },
    qualifying: { format: 'simultaneous', length: { kind: 'laps', laps: 3 } },
  });
  const heatsRace = await raceProfile(api, {
    name: 'Vorläufe und Finale',
    mode: { kind: 'laps', laps: 2 },
    meeting: { format: 'heats_and_final', seeding: 'spread' },
  });
  const club: Club = { api, watch, driverIds, carIds, longRace, heatsRace };

  // The race the results, the log and the records show, with penalties and
  // a correction.
  console.log('Driving the club race …');
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: clubRace });
  await takeLanes(club, team);
  await command(api, { type: 'start', name: 'Dezemberlauf der Clubmeisterschaft 2026' });
  let judged = false;
  await drive(api, watch, field(LANES), 14, {
    miss: (lane, pass) => lane === 1 && pass === 3,
    stop: (lane, pass) => (pass === 7 + (lane % 3) ? 2600 : 0),
    onLap: async (lane, laps) => {
      if (lane !== 2 || laps < 6 || judged) return;
      judged = true;
      await command(api, {
        type: 'give_penalty',
        lane: 2,
        name: penalties.catalog[0].name,
        penalty: { kind: 'time', time_ms: 5000 },
      });
      await command(api, { type: 'correct', lane: 1, correction: { kind: 'split_lap', lap: 3 } });
    },
  });
  await command(api, { type: 'end' }).catch(() => {}); // Over by itself, as a rule.
  await backToSetup(club);
  const race = await newestResult(api, 'race');

  console.log('Driving a race in heats …');
  await startHeats(club);
  for (;;) {
    await driveHeat(club);
    if (watch.snapshot?.state === 'over') break;
    await command(api, { type: 'start' });
  }
  await backToSetup(club);
  const heats = await newestResult(api, 'meeting');

  console.log('Driving a race evening …');
  const template = await call<{ id: number }>(api, 'POST', '/api/evenings/templates', {
    name: 'Vereinsabend mit Training, Qualifying und Rennen',
    sections: ['practice', 'qualifying', 'race'].map((kind) => ({
      kind,
      race_profile: eveningRace,
    })),
  });
  await command(api, { type: 'select_race', id: eveningRace });
  await takeLanes(club, null);
  // It closes by itself once its last section was driven.
  const evening = await call<{ id: number }>(api, 'POST', '/api/evenings', {
    template: template.id,
    name: 'Donnerstagabend im Clubheim Oberbergheim',
  });
  for (const laps of [3, 3, 4]) {
    await sleep(500);
    await command(api, { type: 'start' });
    await drive(api, watch, field(LANES, 200), laps);
    if (laps === 3 && watch.snapshot?.state !== 'over') await command(api, { type: 'end' });
    await backToSetup(club);
  }
  const eveningResult = await newestResult(api, 'race');

  // A series of the two races without a team and rounds still ahead, so
  // that its table has many columns.
  const series = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Clubmeisterschaft Oberbergheim 2026/27',
    kind: 'drivers',
    scheme: {
      points: [10, 8, 6, 5, 4, 3, 2, 1],
      linear: false,
      fastest_lap: 1,
      pole: 1,
      participation: 0,
    },
    drop_results: 1,
    tie_break: 'places',
  });
  for (const result of [heats, eveningResult]) {
    await call(api, 'POST', `/api/series/${series.id}/assign`, { result });
  }
  for (let round = 1; round <= 5; round++) {
    await call(api, 'POST', `/api/series/${series.id}/rounds`, {
      name: `Winterlauf ${round}`,
      date: new Date(Date.now() + round * 14 * 86_400_000).toISOString().slice(0, 10),
      track: track.id,
    });
  }
  // Its next race day, as race control begins it.
  await call(api, 'PUT', `/api/series/${series.id}/entrants`, {
    entrants: driverIds.map((driver, index) => ({ driver, car: carIds[index] ?? null })),
  });
  await call(api, 'PUT', `/api/series/${series.id}/plan`, {
    plan: [
      { kind: 'practice', race_profile: eveningRace },
      { kind: 'qualifying', race_profile: eveningRace },
      { kind: 'race', race_profile: eveningRace },
    ],
  });
  const days = await call<{ id: number; status: string }[]>(api, 'GET', '/api/evenings');
  const planned = days.find((day) => day.status === 'planned');
  if (planned === undefined) fail('The series has no race day ahead.');

  const seed: Seed = {
    race: String(race),
    heats: String(heats),
    driver: String(driverIds[0]),
    car: String(carIds[0]),
    team: String(team),
    series: String(series.id),
    evening: String(evening.id),
    planned: String(planned.id),
    template: String(template.id),
    raceProfile: clubRace,
    trackProfile: track.id,
    marshal: String(user.id),
    // Once the sign-up is open.
    signupKey: '',
  };
  return { club, seed };
}

/** Sets up the race in heats of all eight drivers. */
async function heatsSetup({ api, driverIds, carIds, heatsRace }: Club) {
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: heatsRace });
  await command(api, {
    type: 'set_entrants',
    entrants: driverIds.map((driver, i) => ({ driver, car: carIds[i] })),
  });
  await command(api, { type: 'set_start_order', order: 'manual' });
}

async function startHeats(club: Club) {
  await heatsSetup(club);
  await command(club.api, { type: 'start' });
}

/** Drives the heat just started, with the cars on the lanes it seats. */
async function driveHeat({ api, watch }: Club) {
  await watch.until('the heat', (s) => s.state === 'running');
  const lanes = watch.snapshot!.standings.map(({ lane }) => lane);
  const seated = field(LANES).filter((car) => lanes.includes(car.lane));
  await drive(api, watch, seated, 2);
  await watch.until('the heat to end', (s) => s.state === 'between_runs' || s.state === 'over');
}

// ---------------------------------------------------------------------------
// Taking the pictures

/** Whether the page shows what it is to show: the app mounted, a race view
 * with its race, fonts and pictures loaded. As a string, as this folder is
 * checked without the DOM's types. */
const readyScript = `(() => {
  const app = document.getElementById('app');
  if (app === null || app.childElementCount === 0) return false;
  if (document.querySelector('p.view-message') !== null) return false;
  if (document.fonts.status !== 'loaded') return false;
  return [...document.images].every((image) => image.complete || image.loading === 'lazy');
})()`;

async function until(page: Page, what: string, script: string, timeoutMs = 15_000) {
  const end = Date.now() + timeoutMs;
  while (!(await page.evaluate(script))) {
    if (Date.now() > end) fail(`${page.url()}: timed out waiting for ${what}.`);
    await sleep(50);
  }
}

type Login = NonNullable<Shot['state']['login']>;
/** The cookies of a login of each role: the service refuses many logins at
 * once, so all pages of a role share one. */
type Logins = Record<Login, Awaited<ReturnType<BrowserContext['cookies']>>>;

async function logInBoth(browser: Browser, base: string): Promise<Logins> {
  const cookies = async (name: string) => {
    const context = await browser.newContext({ baseURL: base });
    await logIn(context.request, name, password);
    const kept = await context.cookies();
    await context.close();
    return kept;
  };
  return { admin: await cookies(adminName), race_control: await cookies(marshalName) };
}

/** Opens `shot` in a browser context of its own, ready to be taken. */
async function openShot(browser: Browser, base: string, seed: Seed, logins: Logins, shot: Shot) {
  const { state, size } = shot;
  const mobile = size.class === 'smartphone';
  const context = await browser.newContext({
    baseURL: base,
    viewport: { width: size.width, height: size.height },
    deviceScaleFactor: mobile ? 2 : 1,
    isMobile: mobile,
    hasTouch: size.touch,
    locale: 'de-DE',
    colorScheme: 'light',
    timezoneId: 'Europe/Berlin',
    reducedMotion: 'reduce',
  });
  if (state.login !== undefined) await context.addCookies(logins[state.login]);
  if (state.remembers !== undefined) {
    const store = Object.entries(state.remembers)
      .map((pair) => `localStorage.setItem(${pair.map((text) => JSON.stringify(text)).join(', ')})`)
      .join(';');
    await context.addInitScript(store);
  }
  const page = await context.newPage();
  try {
    await showState(page, base, seed, shot);
  } catch (error) {
    await context.close();
    throw error;
  }
  return { context, page };
}

/** Brings `page` to the state of `shot`. */
async function showState(page: Page, base: string, seed: Seed, shot: Shot) {
  const { state } = shot;
  // Laps on the simulator do not count for the activity: an invented year.
  await page.route('**/api/statistics/activity*', (route) => route.fulfill({ json: activityYear }));
  const path = fillPath(state.path, seed);
  await page.goto(path);
  await until(page, 'the page', readyScript);
  await page.waitForLoadState('networkidle', { timeout: 3000 }).catch(() => {});
  // The app puts another address in place of a page it does not open.
  const shown = new URL(page.url());
  if (shown.pathname !== new URL(path, base).pathname) {
    fail(`${path} (${state.name}) opened ${shown.pathname} instead.`);
  }
  for (const selector of state.click ?? []) {
    // A click event alone: a mouse would show a race view's menu button.
    await page.locator(selector).first().dispatchEvent('click', undefined, { timeout: 10_000 });
    await sleep(200);
  }
  if ((state.click ?? []).length > 0) {
    await page.waitForLoadState('networkidle', { timeout: 3000 }).catch(() => {});
  }
  // Race control's buttons on the chaos button are locked at first.
  if (shot.page === 'view-chaos' && state.login !== undefined) await sleep(3200);
  if (state.touched) await page.locator('body').dispatchEvent('pointermove');
  await until(page, 'the pictures', readyScript);
  await sleep(300);
}

/** Takes the pictures of the page opened and checks it. */
async function take(page: Page, folder: string, shot: Shot): Promise<Measured> {
  const options = { animations: 'disabled', caret: 'hide' } as const;
  const picture = `${shot.file}.png`;
  await page.screenshot({ ...options, path: join(folder, picture) });
  // Before the checks, which scroll.
  if (await page.evaluate('document.documentElement.scrollHeight > innerHeight + 1')) {
    const full = join(folder, `${shot.file}_full.png`);
    await page.screenshot({ ...options, fullPage: true, path: full });
  }
  await page.evaluate(
    `globalThis.sizecheckReach = ${reach.toString()};
     globalThis.sizecheckTells = ${tells.toString()};
     globalThis.sizecheckTucked = ${tucked.toString()};
     globalThis.sizecheckCrowds = ${crowds.toString()};
     globalThis.sizecheckNumbers = ${JSON.stringify(pageNumbers)};
     ${checkScript}`,
  );
  const checks = {
    touch: shot.size.touch,
    view: shot.view,
    large: shot.size.class === 'large',
  };
  const findings = (await page.evaluate(`sizecheck(${JSON.stringify(checks)})`)) as RawFinding[];
  return { shot, picture, findings };
}

/** Runs `work` on each of `items`, `jobs` at a time, keeping the order. */
async function pool<T, R>(items: T[], work: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array(items.length);
  let next = 0;
  const worker = async () => {
    while (next < items.length) {
      const i = next++;
      results[i] = await work(items[i]);
    }
  };
  await Promise.all(Array.from({ length: Math.min(jobs, items.length) }, worker));
  return results;
}

// ---------------------------------------------------------------------------
// The phases of a race

/** The countdown of the start lights is short: the pages are opened before
 * it, a few at a time, and one the lights went out for is taken again. */
async function takeInCountdown(club: Club, shots: Shot[], open: OpenShot, folder: string) {
  const { api, watch } = club;
  const measured: Measured[] = [];
  let waiting = [...shots];
  let atOnce = jobs;
  const lit = () => (watch.snapshot?.start_lights?.red ?? 0) > 0;
  for (let round = 0; waiting.length > 0; round++) {
    if (round > shots.length + 10) fail('The start lights go out before the pictures are taken.');
    const batch = waiting.slice(0, atOnce);
    const opened = await Promise.all(batch.map(open));
    await command(api, { type: 'start' });
    await watch.until('the start lights', () => lit());
    await sleep(250);
    const taken = await Promise.all(
      opened.map(async ({ page }, i) => {
        const one = await take(page, folder, batch[i]);
        return lit() ? one : null;
      }),
    );
    const good = taken.filter((one) => one !== null);
    measured.push(...good);
    const done = new Set(good.map((one) => one.shot));
    waiting = waiting.filter((shot) => !done.has(shot));
    // One at a time where a few together take too long.
    if (good.length < batch.length) atOnce = 1;
    await command(api, { type: 'discard' });
    await watch.until('setup', (s) => s.state === 'setup');
    await Promise.all(opened.map(({ context }) => context.close()));
  }
  return measured;
}

type OpenShot = (shot: Shot) => ReturnType<typeof openShot>;

const during = (shots: Shot[], phase: Phase) =>
  shots.filter((shot) => (shot.state.during ?? 'setup') === phase);

/** Takes the pictures of a phase. One page that does not open must not cost
 * the run: it is told at the end. */
async function takePhase(
  name: Phase,
  due: Shot[],
  open: OpenShot,
  folder: string,
  failed: Failed[],
): Promise<Measured[]> {
  const takeOne = async (shot: Shot): Promise<Measured | null> => {
    let opened: Awaited<ReturnType<OpenShot>> | null = null;
    try {
      opened = await open(shot);
      return await take(opened.page, folder, shot);
    } catch (error) {
      const [why] = String(error instanceof Error ? error.message : error).split('\n');
      console.log(`✗ ${shot.file}: ${why}`);
      failed.push({ file: shot.file, why });
      return null;
    } finally {
      await opened?.context.close();
    }
  };
  console.log(`${name}: ${due.length} combinations …`);
  const taken = await pool(due, takeOne);
  return taken.filter((one) => one !== null);
}

/** Goes through the phases of a race and takes the pictures of each. */
async function takeAll(
  club: Club,
  seed: Seed,
  browser: Browser,
  base: string,
  shots: Shot[],
  folder: string,
  failed: Failed[],
): Promise<Measured[]> {
  const { api, watch } = club;
  const measured: Measured[] = [];
  const logins = await logInBoth(browser, base);
  const open: OpenShot = (shot) => openShot(browser, base, seed, logins, shot);
  const of = (phase: Phase) => during(shots, phase);
  const phase = async (name: Phase) => {
    measured.push(...(await takePhase(name, of(name), open, folder, failed)));
  };
  const any = (...names: Phase[]) => names.some((name) => of(name).length > 0);

  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: club.longRace });
  await takeLanes(club, Number(seed.team));
  await phase('setup');

  if (any('lights')) {
    console.log(`lights: ${of('lights').length} combinations …`);
    measured.push(...(await takeInCountdown(club, of('lights'), open, folder)));
  }

  if (any('running', 'paused', 'over')) {
    await command(api, { type: 'start', name: 'Langstreckenrennen am Samstagabend' });
    let stop = false;
    const options: DriveOptions = {
      halt: () => stop,
      // The second lane never refuels: its tank runs low, then empty.
      stop: (lane, pass) => (lane !== 1 && pass % 14 === 9 + (lane % 4) ? 2400 : 0),
    };
    const driving = drive(api, watch, field(LANES), 2000, options);
    try {
      await watch.until('some laps', (s) => s.standings.every(({ laps }) => laps >= 4));
      for (const [lane, penalty] of [
        [2, { kind: 'time', time_ms: 5000 }],
        [4, { kind: 'stop_and_go' }],
      ] as const) {
        await command(api, { type: 'give_penalty', lane, name: 'Abdrängen', penalty });
      }
      await phase('running');
    } finally {
      stop = true;
      await driving;
    }
    await command(api, { type: 'chaos' });
    await watch.until('the pause', (s) => s.state === 'paused');
    await phase('paused');
    await command(api, { type: 'end' });
    await watch.until('the end', (s) => s.state === 'over');
    // Until the winner screen is in place.
    await sleep(1500);
    await phase('over');
    await backToSetup(club);
  }

  if (any('heats_setup', 'between_heats')) {
    await heatsSetup(club);
    await phase('heats_setup');
    await command(api, { type: 'start' });
    await driveHeat(club);
    await phase('between_heats');
    await command(api, { type: 'discard' });
    await watch.until('setup', (s) => s.state === 'setup');
  }

  // Last, as every page of race control says that a sign-up waits.
  if (any('signup')) {
    await call(api, 'PUT', '/api/signups/wifi', {
      wifi: { name: 'Clubheim Oberbergheim Gäste', password: randomUUID() },
    });
    const desk = await call<{ key: string }>(api, 'POST', '/api/signups/open', { hours: 4 });
    seed.signupKey = desk.key;
    const signup = await api.post(`/api/signup?key=${encodeURIComponent(desk.key)}`, {
      multipart: {
        data: JSON.stringify({
          first_name: 'Friederike-Charlotte',
          last_name: 'Meyer-Landrut-Bergmann',
          car: { kind: 'new', maker: 'Rapido Modellrennsport', model: 'Rallye 90 Quattro' },
        }),
      },
    });
    if (!signup.ok()) fail(`POST /api/signup: ${signup.status()} ${await signup.text()}`);
    await phase('signup');
  }
  return measured;
}

// ---------------------------------------------------------------------------
// The run

/** `folder` made absolute; fails if it lies in the repository or holds
 * something already. */
function outFolder(folder: string): string {
  const path = resolve(folder);
  const inRepo = relative(repoDir, path);
  if (inRepo === '' || !(inRepo.startsWith('..') || isAbsolute(inRepo))) {
    fail(`The folder ${path} lies in the repository; give a folder outside it.`);
  }
  if (existsSync(path) && readdirSync(path).length > 0) {
    fail(`${path} is not empty; give a new or empty folder for a run.`);
  }
  mkdirSync(path, { recursive: true });
  return path;
}

async function run(folder: string, chosen: Tier[]) {
  console.log('Building the UI …');
  const vite = join(uiDir, 'node_modules', 'vite', 'bin', 'vite.js');
  const built = spawnSync(process.execPath, [vite, 'build'], { cwd: uiDir, stdio: 'inherit' });
  if (built.status !== 0) fail('`vite build` failed.');
  const executablePath = findBrowser();
  const binary = buildServer();
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const dataDir = newDataDir('sizecheck');
  let server: ChildProcess | null = null;
  let browser: Browser | null = null;
  let watch: RaceWatch | null = null;
  process.once('SIGINT', () => {
    server?.kill();
    removeDataDir(dataDir);
    process.exit(130);
  });
  const started = Date.now();
  try {
    console.log(`Service on ${base}, data in ${dataDir}, browser ${executablePath}`);
    server = startServer(binary, port, dataDir);
    await waitForServer(base, server);
    browser = await chromium.launch({ executablePath });
    const context = await browser.newContext({ baseURL: base });
    watch = new RaceWatch(base, 'sizecheck');
    const shots = shotsOf(chosen);
    const failed: Failed[] = [];
    const measured: Measured[] = [];
    const unclaimed = during(shots, 'unclaimed');
    if (unclaimed.length > 0) {
      // Nobody is logged in and nothing is seeded yet.
      const nobody: Logins = { admin: [], race_control: [] };
      const running = browser;
      const open: OpenShot = (shot) => openShot(running, base, {} as Seed, nobody, shot);
      measured.push(...(await takePhase('unclaimed', unclaimed, open, folder, failed)));
    }
    const { club, seed } = await seedClub(context.request, watch);
    measured.push(...(await takeAll(club, seed, browser, base, shots, folder, failed)));
    const order = new Map(shots.map((shot, i) => [shot.file, i]));
    measured.sort((a, b) => order.get(a.shot.file)! - order.get(b.shot.file)!);
    const findings = mergeFindings(measured);
    writeFileSync(
      join(folder, 'report.json'),
      `${JSON.stringify(
        {
          tiers: chosen,
          phases,
          pictures: measured.map(({ shot, picture, findings }) => ({
            tier: shot.tier,
            page: shot.page,
            state: shot.state.name,
            size: sizeName(shot.size),
            demand: shot.demand,
            path: shot.state.path,
            picture,
            findings: findings.length,
          })),
          findings,
          failed,
        },
        null,
        2,
      )}\n`,
    );
    writeFileSync(join(folder, 'report.md'), reportText(chosen, measured, findings, failed));
    const seconds = Math.round((Date.now() - started) / 1000);
    const counts = severities.map(
      (severity) => `${findings.filter((each) => each.severity === severity).length} ${severity}s`,
    );
    console.log(
      `\nLooked at ${measured.length} combinations of page, state and size in ${seconds} s: ` +
        `${counts.join(', ')}.\nSee ${join(folder, 'report.md')}.`,
    );
    if (failed.length > 0) {
      console.log(`${failed.length} could not be taken, see the report.`);
      process.exitCode = 1;
    }
  } finally {
    watch?.close();
    await browser?.close();
    if (server !== null) await stopServer(server);
    removeDataDir(dataDir);
  }
}

const usage = `Usage:
  pnpm sizecheck <folder> [<tiers>]   look at the pages of these tiers (B,A; every tier without)`;

async function main() {
  const [folder, tierArgument, ...rest] = process.argv.slice(2);
  const chosen = parseTiers(tierArgument);
  if (folder === undefined || folder === '' || folder.startsWith('-')) fail(usage);
  if (chosen === null || rest.length > 0) fail(usage);
  await run(outFolder(folder), chosen);
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
