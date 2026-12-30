// Takes the screenshots the handbook asks for and writes them to
// `docs/user/src/images/`, and the README's pictures (`readme-*.png`) to
// `assets/screenshots/`. Run by hand with `pnpm screenshots` in `ui/` (see
// "Screenshots" in `docs/development/building.md`), never in CI.
//
// The handbook marks a wanted screenshot with an HTML comment such as
// `<!-- screenshot: Admin → Users, the list … -->`, which is replaced by the
// picture (`![…](../images/<file>)`) once it is good. Each shot below names
// the marker it answers by its exact text and the file it writes; a shot
// whose marker is gone is fine as long as a page shows its file. At the end
// the script counts the shots taken, those already in the pages, and lists
// the markers still open.
//
// It starts its own service (the workspace's debug build) on a free port
// with a fresh data folder in the system's temporary folder, seeds it over
// the HTTP API with invented drivers, cars and runs on the simulator, takes
// the pictures in a local Chromium or Chrome, and then stops the service
// and deletes the folder. It never changes a real installation; it only
// reads the Piper voice that `SLOTPILOT_SCREENSHOT_VOICE` names, if any, for
// the speech settings, and runs the OSC firmware's simulator that
// `SLOTPILOT_SCREENSHOT_OSC_SIM` names, if any, for the OSRP shots (only
// where nothing can leave the computer, see `osrpShots`). For the
// network settings it starts a second service that listens on every
// address, only where the computer's one network is a dummy interface with
// an invented address (see `networkSettings`). Where a page shows the data
// folder or the address, it shows those of a system service instead (see
// `Camera.swaps`). For the series package it starts two more services, one per
// club (see `seriesPackage`).
//
// `pnpm screenshots <text>` takes only the shots whose file name contains
// the text (`pnpm screenshots readme`: the README's); the service is seeded
// the same way.
//
// TODO, markers without a shot yet:
// - Outside the browser: the tray menu on Linux, the macOS menu bar, the
//   Windows installer.

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  writeFileSync,
} from 'node:fs';
import { randomUUID } from 'node:crypto';
import { networkInterfaces } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { chromium, type APIRequestContext, type Browser, type Page } from 'playwright';
import {
  buildServer,
  call,
  command,
  fail,
  findBrowser,
  freePort,
  logIn,
  newDataDir,
  portFree,
  removeDataDir,
  repoDir,
  setUpAdministrator,
  sleep,
  startServer,
  stopServer,
  uiDir,
  waitForServer,
} from './service.ts';
import { cars, drive, drivers, fourLanes, RaceWatch, type DriveOptions } from './race.ts';
import { activityEvening, activityYear } from './screenshotActivity.ts';
import type { components } from '../src/lib/api-types.ts';
import { builtinViewId, type BuiltinViewName } from '../src/lib/views/viewIds.ts';
import {
  exampleImages,
  exampleLayout,
  missingBlockLayout,
  pluginBlockLayout,
  type LayoutFile,
} from './screenshotLayouts.ts';

/** The id of the package of the part `id` (`club` of `club/layout`). */
function packageOf(id: string): string {
  return id.split('/')[0] ?? id;
}

const handbookDir = join(repoDir, 'docs', 'user', 'src');
const imagesDir = join(handbookDir, 'images');
const readmeImagesDir = join(repoDir, 'assets', 'screenshots');
const viewport = { width: 1280, height: 800 };
/** Hides the notices that pop up over whatever is below them; those in race
 * control's bar have a line of their own there and stay. */
const hideNotices = '.notices:not(.in-bar) { display: none !important; }';
/** Wide enough for the race page's two columns beside the side menu. */
const raceWidth = 1440;
/** The window of the pictures of the race view designs. */
const designSize = { width: 1280, height: 720 };

/** The path of the built-in race view `name`: by its id, which its links
 * name it by. Pictures are named after the short name. */
const viewPath = (name: BuiltinViewName) => `/view/${builtinViewId(name)}`;
/** The address of the view `id` of a package, `<package>/<part>`: two
 * parts of the path, each encoded. */
const packageViewPath = (id: string) => `/view/${id.split('/').map(encodeURIComponent).join('/')}`;
/** The race views of the handbook's gallery
 * (`race-control/design-<name>-<mode>.png`), each with the rest of its
 * query, but the bracket, which shows a race of its own (`heatsAndBracket`).
 * A view built in later joins one of them (`scripts/screenshots.test.ts`). */
const galleryViews = [
  ['tv', ''],
  ['tower', ''],
  ['cockpit', '&lanes=1'],
  ['columns', ''],
  ['sport', ''],
  ['chrono', ''],
  ['vintage', ''],
  ['boards', ''],
  ['phone', '&lanes=1,2'],
  ['chaos', '&lanes=2'],
] as const satisfies readonly (readonly [BuiltinViewName, string])[];
const adminName = 'admin';
/** The password of both users; made anew each time, since the service
 * listens only for the few minutes the script runs. */
const password = randomUUID();
const marshalName = 'marshal';
/** The name of the race on four lanes, given as it starts. */
const raceName = 'Club race December';
const displayAddress = 'http://192.168.1.20:8080';
const filter = process.argv[2] ?? '';

// ---------------------------------------------------------------------------
// The race over the WebSocket (`race.ts`)

/** Each driver's lap time on the simulator, in the order of `drivers`:
 * Mia the fastest, Ben the slowest. */
const paces = [3050, 3150, 3250, 3350, 3450, 3550];

/** Drives the run under way, once its lights are out, with the cars on the
 * lanes it seats (a heat may leave lanes empty), each at its driver's pace,
 * until each has `laps` laps or the run is over. */
async function driveSeated(
  api: APIRequestContext,
  watch: RaceWatch,
  driverIds: number[],
  laps: number,
  options: DriveOptions = {},
) {
  await watch.until(
    'the start',
    (s) => s.state === 'running' && (s.start_lights === null || s.start_lights.red === 0),
  );
  const snapshot = watch.snapshot;
  if (snapshot === null) fail('No snapshot.');
  const cars = snapshot.standings.map(({ lane }) => {
    const driver = snapshot.track.lanes[lane]?.driver?.id ?? -1;
    return { lane, lapMs: paces[driverIds.indexOf(driver)] ?? 3400 };
  });
  await drive(api, watch, cars, laps, options);
}

// ---------------------------------------------------------------------------
// Markers

interface Marker {
  file: string;
  line: number;
  text: string;
}

/** Every `<!-- screenshot: … -->` in the handbook's pages. */
function findMarkers(dir = handbookDir): Marker[] {
  const markers: Marker[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      markers.push(...findMarkers(path));
    } else if (entry.name.endsWith('.md')) {
      readFileSync(path, 'utf8')
        .split('\n')
        .forEach((content, index) => {
          for (const match of content.matchAll(/<!--\s*[Ss]creenshot:?\s*(.*?)\s*-->/g)) {
            markers.push({ file: relative(handbookDir, path), line: index + 1, text: match[1] });
          }
        });
    }
  }
  return markers;
}

/** The files under `images/` that the handbook's pages show
 * (`![…](../images/<file>)`), as `<file>`. */
function findPictures(dir = handbookDir): Set<string> {
  const pictures = new Set<string>();
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      for (const file of findPictures(path)) pictures.add(file);
    } else if (entry.name.endsWith('.md')) {
      const content = readFileSync(path, 'utf8');
      for (const match of content.matchAll(/!\[[^\]]*\]\((?:\.\.?\/)*images\/([^)\s]+)/g)) {
        pictures.add(match[1]);
      }
    }
  }
  return pictures;
}

// ---------------------------------------------------------------------------
// Shots

/** What a shot is taken of: the page, or one element of it. */
interface ShotOptions {
  /** Only this element, if given. */
  element?: string;
  /** A taller window for this shot, for a page longer than the usual
   * height; the side menu, which is as high as the window, grows with it. */
  height?: number;
  /** A wider window for this shot. */
  width?: number;
  /** Whether to show the paths and addresses of a real installation in
   * place of the script's own (`Camera.swaps`). */
  retouch?: boolean;
}

/** Replaces, in the page's text and fields, each `from` by its `to`. A
 * string, as this file is checked without the DOM's types. */
const retouchScript = `(swaps) => {
  const swap = (text) => swaps.reduce((done, [from, to]) => done.split(from).join(to), text);
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const text = swap(node.nodeValue);
    if (text !== node.nodeValue) node.nodeValue = text;
  }
  for (const field of document.querySelectorAll('input, textarea')) {
    const value = swap(field.value);
    if (value !== field.value) field.value = value;
  }
}`;

/** The size of the pictures of the introduction's feature cards, in the
 * cards' shape of 16:10 (`docs/user/css/gallery.css`). */
const introSize = { width: 960, height: 600 };

/** The part of a page a feature card of the introduction shows. */
interface IntroCrop {
  /** The window the page is opened in, without the side menu. */
  window: { width: number; height: number };
  /** The elements to show, by selector; each selector's first match. */
  around: string[];
  /** Room around them, in CSS pixels; 16 if not given. */
  pad?: number;
  /** Device pixels per CSS pixel; 2 if not given, more for a small part. */
  density?: number;
}

/** The box around the first match of each of `selectors` with `pad` of
 * room, widened around its middle or made taller below to the shape of
 * `introSize`, and kept inside the window. */
async function cardShape(page: Page, selectors: string[], pad: number) {
  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;
  for (const selector of selectors) {
    const box = await page.locator(selector).first().boundingBox();
    if (box === null) fail(`Nothing to show for "${selector}" on ${page.url()}.`);
    left = Math.min(left, box.x);
    top = Math.min(top, box.y);
    right = Math.max(right, box.x + box.width);
    bottom = Math.max(bottom, box.y + box.height);
  }
  let width = right - left + 2 * pad;
  let height = bottom - top + 2 * pad;
  const ratio = introSize.width / introSize.height;
  if (width / height < ratio) width = height * ratio;
  else height = width / ratio;
  const window = page.viewportSize() ?? viewport;
  const within = (start: number, size: number, room: number) =>
    Math.max(0, Math.min(start, room - size));
  return {
    x: within((left + right - width) / 2, width, window.width),
    y: within(top - pad, height, window.height),
    width,
    height,
  };
}

class Camera {
  /** The handbook's shots taken, by marker text: the file written. */
  readonly taken = new Map<string, string>();
  /** For shots taken with `retouch`: the script's own data folder and
   * address, each with what a real installation would show in its place.
   * Only paths and addresses, never numbers or features. */
  swaps: [string, string][] = [];
  readonly #markers: Marker[];
  readonly #pictures: Set<string>;

  constructor(markers: Marker[], pictures: Set<string>) {
    this.#markers = markers;
    this.#pictures = pictures;
  }

  /** Whether a page shows `images/<file>`. */
  pictured(file: string): boolean {
    return this.#pictures.has(file);
  }

  /** Takes a shot of `page` for the marker `text` into `images/<file>`. */
  async shot(page: Page, file: string, text: string, options: ShotOptions = {}) {
    if (!this.pictured(file) && !this.#markers.some((marker) => marker.text === text)) {
      console.warn(`! ${file}: no page shows it and no marker "${text}" asks for it; taken anyway`);
    }
    if (!file.includes(filter)) return;
    await this.#take(page, join(imagesDir, ...file.split('/')), options);
    this.taken.set(text, file);
    console.log(`✓ ${file}`);
  }

  /** Takes a picture of the README, `readme-<name>.png`, into
   * `assets/screenshots/`. */
  async readme(page: Page, name: string, options: ShotOptions = {}) {
    const file = `readme-${name}.png`;
    if (!file.includes(filter)) return;
    await this.#take(page, join(readmeImagesDir, file), options);
    console.log(`✓ assets/screenshots/${file}`);
  }

  /** Takes a picture of `page` into `images/<file>` that no page shows
   * yet, so without a marker. */
  async picture(page: Page, file: string, options: ShotOptions = {}) {
    if (!file.includes(filter)) return;
    await this.#take(page, join(imagesDir, ...file.split('/')), options);
    console.log(`✓ ${file}`);
  }

  /** Takes pictures of several pages at the same moment, each into
   * `images/<file>`, that no page shows yet. */
  async pictures(shots: { file: string; page: Page }[]) {
    const wanted = shots.filter(({ file }) => file.includes(filter));
    if (wanted.length === 0) return;
    const taken = await this.together(wanted.map(({ page }) => page));
    for (const [i, { file }] of wanted.entries()) {
      const path = join(imagesDir, ...file.split('/'));
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, taken[i]);
      console.log(`✓ ${file}`);
    }
  }

  /** Takes the picture of a feature card of the handbook's introduction,
   * `images/intro/<name>.png`: a cut of the page `from` shows, without the
   * side menu, so that it can be read at the card's size. The page is
   * opened anew with the same login in a window of `window`, with the menu
   * closed and at a higher pixel density; `crop` says the part to show,
   * which is widened to the card's shape. That part, scaled to `introSize`,
   * is the picture. */
  async intro(from: Page, name: string, crop: IntroCrop) {
    const file = `intro/${name}.png`;
    if (!file.includes(filter)) return;
    const browser = from.context().browser() ?? fail('No browser behind the page.');
    const context = await browser.newContext({
      viewport: crop.window,
      deviceScaleFactor: crop.density ?? 2,
      locale: 'en-US',
      colorScheme: 'light',
      timezoneId: 'Europe/Berlin',
      reducedMotion: 'reduce',
      storageState: await from.context().storageState(),
    });
    // A string, as this file is checked without the DOM's types.
    await context.addInitScript("localStorage.setItem('menu', 'closed')");
    const page = await context.newPage();
    await open(page, from.url());
    await page.addStyleTag({ content: hideNotices });
    await page.evaluate('document.fonts.ready');
    await sleep(500);
    const clip = await cardShape(page, crop.around, crop.pad ?? 16);
    const shot = await page.screenshot({ clip });
    await context.close();
    const scaled = await browser.newPage({ viewport: introSize });
    const data = `data:image/png;base64,${shot.toString('base64')}`;
    await scaled.setContent(
      `<!DOCTYPE html><html><head><style>html,body{margin:0;overflow:hidden}` +
        `img{display:block;width:${introSize.width}px;height:${introSize.height}px}` +
        `</style></head><body><img src="${data}"></body></html>`,
      { waitUntil: 'load' },
    );
    const path = join(imagesDir, 'intro', `${name}.png`);
    mkdirSync(dirname(path), { recursive: true });
    await scaled.screenshot({ path });
    await scaled.close();
    console.log(`✓ ${file}`);
  }

  /** Whether the README's picture `file` in `assets/screenshots/` is to be
   * taken; the social preview counts as one of them. */
  wantsReadme(file: string): boolean {
    return (file.startsWith('readme-') ? file : `readme-${file}`).includes(filter);
  }

  /** Pictures of `pages` taken at the same moment, as PNG data. */
  async together(pages: Page[]): Promise<Buffer[]> {
    for (const page of pages) {
      await page.addStyleTag({ content: hideNotices });
      await page.evaluate('document.fonts.ready');
    }
    return Promise.all(pages.map((page) => page.screenshot()));
  }

  /** Renders `html` in a window of `size` into `assets/screenshots/<file>`,
   * a picture made of other pictures for the README or GitHub. */
  async compose(
    browser: Browser,
    file: string,
    html: string,
    size: { width: number; height: number },
  ) {
    if (!this.wantsReadme(file)) return;
    const page = await browser.newPage({ viewport: size });
    await page.setContent(html, { waitUntil: 'load' });
    await page.evaluate('document.fonts.ready');
    const path = join(readmeImagesDir, file);
    mkdirSync(dirname(path), { recursive: true });
    await page.screenshot({ path });
    await page.close();
    console.log(`✓ assets/screenshots/${file}`);
  }

  async #take(page: Page, path: string, options: ShotOptions) {
    mkdirSync(dirname(path), { recursive: true });
    await page.addStyleTag({ content: hideNotices });
    const size = page.viewportSize() ?? viewport;
    const resize = options.height !== undefined || options.width !== undefined;
    if (resize) {
      await page.setViewportSize({
        width: options.width ?? size.width,
        height: options.height ?? size.height,
      });
    }
    // A string, as this file is checked without the DOM's types.
    await page.evaluate('document.fonts.ready');
    await sleep(300);
    if (options.retouch) {
      await page.evaluate(`(${retouchScript})(${JSON.stringify(this.swaps)})`);
    }
    if (options.element) {
      await page.locator(options.element).first().screenshot({ path });
    } else {
      await page.screenshot({ path });
    }
    if (resize) await page.setViewportSize(size);
  }
}

// ---------------------------------------------------------------------------
// The tour

/** A browser context in English at the fixed size, logged in as `user`
 * if given; set to reduce motion if `still` (no confetti on the winner
 * screen). */
async function openContext(browser: Browser, base: string, user?: string, still = false) {
  const context = await browser.newContext({
    baseURL: base,
    viewport,
    locale: 'en-US',
    colorScheme: 'light',
    timezoneId: 'Europe/Berlin',
    reducedMotion: still ? 'reduce' : 'no-preference',
  });
  if (user !== undefined) {
    await logIn(context.request, user, password);
  }
  const page = await context.newPage();
  return { context, api: context.request, page };
}

/** A display for the README's pictures, without a login: `path` in a
 * window of `size`, as a phone if `phone` (touch, twice the pixels), set to
 * reduce motion if `still` (no confetti on the winner screen). */
async function openDisplay(
  browser: Browser,
  base: string,
  path: string,
  size: { width: number; height: number },
  {
    phone = false,
    still = false,
    colorScheme = 'dark',
  }: { phone?: boolean; still?: boolean; colorScheme?: 'light' | 'dark' } = {},
) {
  const context = await browser.newContext({
    baseURL: base,
    viewport: size,
    deviceScaleFactor: phone ? 2 : 1,
    isMobile: phone,
    hasTouch: phone,
    locale: 'en-US',
    colorScheme,
    timezoneId: 'Europe/Berlin',
    reducedMotion: still ? 'reduce' : 'no-preference',
  });
  const page = await context.newPage();
  await open(page, path);
  return { context, page };
}

/** Opens `path` and waits until the page has loaded its data. */
async function open(page: Page, path: string) {
  await page.goto(path);
  await settle(page);
}

/** Waits until the page has loaded its data; pages that poll never go
 * quiet, so not longer than a few seconds. */
async function settle(page: Page) {
  await page.waitForLoadState('networkidle', { timeout: 5000 }).catch(() => {});
}

async function tour(browser: Browser, base: string, camera: Camera, dataDir: string) {
  const { context, api, page } = await openContext(browser, base);

  // A fresh installation: the page that creates the first administrator.
  await open(page, '/');
  await page.getByRole('textbox').first().waitFor();
  await camera.shot(
    page,
    'operations/create-administrator.png',
    'the page Create administrator on a fresh installation',
  );
  await setUpAdministrator(api, adminName, password);
  // Links and QR codes as a club's network would have them; the service
  // itself listens on this computer only.
  await call(api, 'PUT', '/api/settings/display-address', { fixed: displayAddress });
  await open(page, '/');
  await camera.shot(
    page,
    'getting-started/first-race-setup.png',
    'Race page right after creating the administrator, in setup with the default profiles chosen',
    { width: raceWidth, height: 830 },
  );

  // Drivers, cars, a team, a user for race control.
  const driverIds: number[] = [];
  for (const driver of drivers) {
    driverIds.push((await call<{ id: number }>(api, 'POST', '/api/drivers', driver)).id);
  }
  const carIds: number[] = [];
  for (const car of cars) {
    carIds.push((await call<{ id: number }>(api, 'POST', '/api/cars', car)).id);
  }
  const team = await call<{ id: number }>(api, 'POST', '/api/teams', {
    name: 'Night Owls',
    short_name: 'OWL',
    members: [driverIds[4], driverIds[5]],
  });
  await call(api, 'POST', '/api/users', {
    name: marshalName,
    password,
    role: 'race_control',
  });

  const watch = new RaceWatch(base);
  try {
    await racing(browser, base, camera, {
      api,
      page,
      dataDir,
      watch,
      driverIds,
      carIds,
      team: team.id,
    });
  } finally {
    watch.close();
  }
  await adminPages(camera, api, page, dataDir);
  await funFact(camera, browser, base, api);
  // Last, so that no other picture shows its results.
  await finishedDay(browser, base, camera, api, driverIds);
  await context.close();
}

interface Seeded {
  api: APIRequestContext;
  page: Page;
  /** The service's data folder, for packages copied in by hand. */
  dataDir: string;
  watch: RaceWatch;
  driverIds: number[];
  carIds: number[];
  team: number;
}

/** Runs on the simulator and the pages that show them. */
async function racing(browser: Browser, base: string, camera: Camera, seeded: Seeded) {
  const { api, page, watch, driverIds, carIds, team } = seeded;

  // A race on the default two lanes, as the first race page has it.
  await command(api, { type: 'assign_lane', lane: 0, driver: driverIds[0], car: carIds[0] });
  await command(api, { type: 'assign_lane', lane: 1, driver: driverIds[1], car: carIds[1] });
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: 'laps-10' });
  await open(page, '/');
  await command(api, { type: 'start' });
  await drive(
    api,
    watch,
    [
      { lane: 0, lapMs: 3200 },
      { lane: 1, lapMs: 3400 },
    ],
    4,
  );
  await camera.shot(
    page,
    'getting-started/first-race-running.png',
    'Race page during a race with the simulator, both lanes driving, the hint line with the simulator keys',
    { width: raceWidth },
  );
  await camera.intro(page, 'race-control', {
    window: { width: 1000, height: 800 },
    around: ['nav.controls', '.race-run .standings > table'],
  });
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');

  // Four lanes, a race profile with a penalty catalog, a team on lane 2.
  const track = await call<{ id: string }>(api, 'POST', '/api/tracks', fourLanes);
  const laps10 = (
    await call<{ id: string; profile: Record<string, unknown> }[]>(api, 'GET', '/api/races')
  ).find((race) => race.id === 'laps-10');
  if (laps10 === undefined) fail('The default race profile "laps-10" is missing.');
  const clubRace = await call<{ id: string }>(api, 'POST', '/api/races', {
    ...laps10.profile,
    name: 'Club race',
    penalties: {
      catalog: [
        { name: 'Cutting the track', penalty: { kind: 'time', time_s: 5 } },
        { name: 'Pushing off', penalty: { kind: 'laps', laps: 1 } },
        { name: 'Unsafe pit release', penalty: { kind: 'stop_and_go' } },
      ],
    },
  });
  await command(api, { type: 'select_track', id: track.id });
  await command(api, { type: 'select_race', id: clubRace.id });
  await command(api, { type: 'assign_lane', lane: 0, driver: driverIds[0], car: carIds[0] });
  await command(api, {
    type: 'assign_lane',
    lane: 1,
    driver: driverIds[4],
    car: carIds[1],
    team,
    co_drivers: [driverIds[5]],
  });
  await command(api, { type: 'assign_lane', lane: 2, driver: driverIds[2], car: carIds[2] });
  await command(api, { type: 'assign_lane', lane: 3, driver: driverIds[3], car: carIds[3] });
  await open(page, '/');
  await camera.shot(
    page,
    'race-control/drivers-cars-teams-lanes.png',
    'Race page in setup, Drivers and cars with a driver and a car on lane 1 and a team of two on lane 2',
    { width: raceWidth, element: '.race-setup .drivers' },
  );
  await camera.intro(page, 'drivers', {
    window: { width: 840, height: 1300 },
    around: ['section:has(> .setup-table)'],
  });
  const marshal = await openContext(browser, base, marshalName);
  await open(marshal.page, '/');
  const nameField = marshal.page.getByLabel('Name of the race');
  await nameField.fill(raceName);
  await nameField.blur();
  await camera.shot(
    marshal.page,
    'race-control/practice-qualifying-race-setup.png',
    'Race page in setup, logged in as race control, with kind, profiles and lane table',
    { width: raceWidth, height: 900 },
  );
  await marshal.context.close();

  // Practice first, a little slower than the race, so the race sets the
  // track record.
  const four = [
    { lane: 0, lapMs: 3100 },
    { lane: 1, lapMs: 3300 },
    { lane: 2, lapMs: 3450 },
    { lane: 3, lapMs: 3700 },
  ];
  await command(api, { type: 'select_kind', kind: 'practice' });
  await command(api, { type: 'start' });
  await drive(
    api,
    watch,
    four.map((car) => ({ ...car, lapMs: car.lapMs + 700 })),
    4,
  );
  await command(api, { type: 'end' });
  await watch.until('the practice to end', (s) => s.state === 'over');
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');

  // The race, watched on the TV big screen; for the README also in the
  // dark and on a phone, and its winner screen (the winner's card beside
  // the list of four) on a display that reduces motion, so no confetti
  // covers it.
  await command(api, { type: 'select_kind', kind: 'race' });
  const tv = await openContext(browser, base);
  await open(tv.page, viewPath('tv'));
  const wide = { width: 1600, height: 900 };
  const readmeViews = {
    tv: await openDisplay(browser, base, `${viewPath('tv')}?mode=dark`, wide),
    phone: await openDisplay(
      browser,
      base,
      `${viewPath('phone')}?lanes=1,2&mode=dark`,
      { width: 390, height: 780 },
      { phone: true },
    ),
    winner: await openDisplay(browser, base, `${viewPath('tv')}?mode=dark`, wide, {
      still: true,
    }),
  };
  await open(page, '/');
  await command(api, { type: 'start', name: raceName });
  // Lane 3's sensor bounces once, lane 2's misses a pass, which race
  // control splits again; the team changes drivers halfway; lane 4 gets a
  // penalty.
  let changed = false;
  let penalised = false;
  await drive(api, watch, four, 10, {
    bounce: (lane, pass) => lane === 2 && pass === 3,
    miss: (lane, pass) => lane === 1 && pass === 3,
    onLap: async (lane, laps) => {
      if (lane === 1 && laps >= 5 && !changed) {
        changed = true;
        await command(api, { type: 'change_driver', lane: 1, driver: driverIds[5] });
      }
      if (lane !== 3 || laps !== 5 || penalised) return;
      penalised = true;
      await command(api, {
        type: 'give_penalty',
        lane: 3,
        name: 'Cutting the track',
        penalty: { kind: 'time', time_ms: 5000 },
      });
      await command(api, { type: 'correct', lane: 1, correction: { kind: 'split_lap', lap: 3 } });
      await camera.shot(
        tv.page,
        'race-control/race-views-tv.png',
        'the TV big screen during a race with four lanes',
      );
      await camera.readme(readmeViews.tv.page, 'tv');
      await camera.readme(readmeViews.phone.page, 'phone');
      await camera.readme(page, 'race-control', wide);
      await camera.shot(
        page,
        'race-control/practice-qualifying-race-commands.png',
        'Race page command bar while a race runs, with Pause, End race, Restart race and Discard race',
        { element: 'nav.controls' },
      );
      // The forms opened at the driver's row, the list of both below them.
      await page.setViewportSize({ width: raceWidth, height: 1000 });
      const form = page.locator('.race-form');
      const openForm = (name: string) => page.getByRole('button', { name }).first().click();
      await openForm('Penalty for ');
      await camera.shot(
        page,
        'race-control/penalties-panel.png',
        'Race page with the penalty form of a driver open beside the standings: the catalog buttons, the free form and the list of penalties and corrections',
        { element: '.race-run .columns' },
      );
      await form.press('Escape');
      await openForm('Correction for ');
      await camera.shot(
        page,
        'race-control/corrections-panel.png',
        'Race page with the correction form of a driver open beside the standings and a split lap in the list',
        { element: '.race-run .side' },
      );
      await form.press('Escape');
      await page.setViewportSize(viewport);
    },
  });
  await watch.until('the race to end', (s) => s.state === 'over');
  // Until the winner screen is in place.
  await sleep(1500);
  await camera.readme(readmeViews.winner.page, 'winner');
  for (const view of Object.values(readmeViews)) await view.context.close();
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');

  // The saved race.
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const race = results.find((result) => result.kind === 'race');
  if (race === undefined) fail('The race was not saved.');
  await open(page, `/results/${race.id}/view`);
  await camera.shot(
    page,
    'race-control/results-race.png',
    'a saved race result with the buttons at the top, the classification and the lap times',
  );
  await open(page, `/analysis?result=${race.id}`);
  await camera.shot(
    page,
    'race-control/results-analysis.png',
    'the analysis of a race with four lanes: chart, most consistent driver, driver cards with sectors',
  );
  await camera.intro(page, 'results', {
    window: { width: 900, height: 800 },
    around: ['.analysis .titles', '.analysis section.chart'],
  });
  await camera.readme(page, 'analysis', wide);
  await open(page, `/log?result=${race.id}`);
  for (const box of await page.locator('fieldset.filter input[type=checkbox]').all()) {
    const label = (await box.locator('xpath=..').innerText()).trim();
    const wanted = label === 'Passes' || label === 'Only passes not counted';
    if ((await box.isChecked()) !== wanted) await box.setChecked(wanted);
  }
  await camera.shot(
    page,
    'race-control/results-event-log.png',
    'Public → Event log of a saved race, filtered to "Passes" with "Only passes not counted"',
  );
  // The printed result and its certificates with the logo for printouts,
  // the certificates with a design of the club's own among the designs.
  // The result in dark mode, printed light: `emulateMedia` sends no
  // `beforeprint`, so the page gets it here.
  await setPrintLogo(api, true);
  const ownDesign = await sampleCertificateDesign(api);
  await page.emulateMedia({ colorScheme: 'dark' });
  await open(page, `/results/${race.id}/view`);
  await page.evaluate("window.dispatchEvent(new Event('beforeprint'))");
  await page.emulateMedia({ media: 'print' });
  await camera.shot(
    page,
    'race-control/results-print.png',
    'a saved race printed in dark mode: light, with the logo for printouts at the top right',
    { height: 1100 },
  );
  await page.evaluate("window.dispatchEvent(new Event('afterprint'))");
  await page.emulateMedia({ media: null, colorScheme: 'light' });
  await open(page, `/results/${race.id}/certificates`);
  await page.locator('label.design', { hasText: 'Club frame' }).waitFor();
  await sleep(1500);
  await camera.shot(
    page,
    'race-control/certificates.png',
    'the certificates of a race, the design previews, the texts and For whom',
  );
  await camera.intro(page, 'records', {
    window: { width: 1000, height: 800 },
    around: ['fieldset.plain legend', 'label.design:nth-child(1)', 'label.design:nth-child(2)'],
    pad: 12,
    density: 3,
  });
  const deleted = await api.delete(`/api/extensions/${packageOf(ownDesign)}`);
  if (!deleted.ok()) fail(`DELETE /api/extensions/${packageOf(ownDesign)}: ${deleted.status()}`);
  await setPrintLogo(api, false);
  await open(page, '/records');
  await camera.shot(
    page,
    'race-control/records.png',
    'Public → Records, the track record at the top and the Drivers tab',
  );
  await activity(camera, page);

  // A replay at twice the speed on every display; race control's own
  // display shows the replay bar while the mouse moves.
  await tv.context.close();
  const display = await page.context().newPage();
  await open(display, viewPath('tv'));
  await command(api, { type: 'replay_start', result: race.id });
  await command(api, { type: 'replay_control', speed: 2 });
  await sleep(9000);
  await display.mouse.move(640, 400);
  await display.mouse.move(660, 420);
  await camera.shot(
    display,
    'race-control/results-replay.png',
    'a race view during a replay, with "Replay · 2×" at the top and the replay bar at the bottom',
  );
  await command(api, { type: 'replay_stop' });
  await watch.until('setup', (s) => s.state === 'setup');
  await display.close();

  await podium(browser, base, camera, seeded);
  const rounds = [
    await endurance(browser, base, camera, seeded),
    await heatsAndBracket(browser, base, camera, seeded),
    await wetAndDry(camera, seeded),
  ];
  await metreLap(camera, seeded);
  await driverChange(camera, seeded);
  await groupsAndTurns(camera, seeded);
  const evening = await raceEvening(camera, seeded);
  await series(camera, seeded, [...rounds, evening.race], evening.qualifying, evening.profile);
  // After all of the races, so that the drivers' figures differ.
  await open(page, '/statistics');
  await camera.shot(
    page,
    'race-control/statistics.png',
    'Public → Statistics, Drivers tab with the filter above and the teams below',
  );
}

/** The winner screen with three drivers on the podium, a new track record
 * and the table of a series: a short race on a track of three lanes after a
 * slower practice on it, the race day of a series that is deleted again.
 * After the pages above, so they show only the four lanes. */
async function podium(browser: Browser, base: string, camera: Camera, seeded: Seeded) {
  const { api, watch, driverIds, carIds } = seeded;
  const track = await call<{ id: string }>(api, 'POST', '/api/tracks', {
    ...fourLanes,
    name: 'Short track',
    lanes: fourLanes.lanes.slice(0, 3),
  });
  const races = await call<{ id: string; profile: Record<string, unknown> }[]>(
    api,
    'GET',
    '/api/races',
  );
  const laps10 = races.find((race) => race.id === 'laps-10');
  if (laps10 === undefined) fail('The default race profile "laps-10" is missing.');
  const sprint = await call<{ id: string }>(api, 'POST', '/api/races', {
    ...laps10.profile,
    name: 'Sprint',
    mode: { kind: 'laps', laps: 5 },
  });
  await command(api, { type: 'select_track', id: track.id });
  await command(api, { type: 'select_race', id: sprint.id });
  await command(api, { type: 'set_entrants', entrants: [] });
  for (const lane of [0, 1, 2]) {
    await command(api, {
      type: 'assign_lane',
      lane,
      driver: driverIds[lane],
      car: carIds[lane],
    });
  }
  const three = [
    { lane: 0, lapMs: 3000 },
    { lane: 1, lapMs: 3150 },
    { lane: 2, lapMs: 3300 },
  ];
  await command(api, { type: 'select_kind', kind: 'practice' });
  await command(api, { type: 'start' });
  await drive(
    api,
    watch,
    three.map((car) => ({ ...car, lapMs: car.lapMs + 700 })),
    3,
  );
  await command(api, { type: 'end' });
  await watch.until('the practice to end', (s) => s.state === 'over');
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');

  const cup = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Sprint Cup',
    kind: 'drivers',
    scheme: clubScheme,
    drop_results: 0,
    tie_break: 'places',
  });
  const [day] = await call<{ id: number }[]>(api, 'POST', '/api/evenings/plan', {
    series: cup.id,
    evenings: [
      {
        name: '',
        date: null,
        track: track.id,
        entrants: [0, 1, 2].map((i) => ({ driver: driverIds[i], car: carIds[i] })),
        plan: [{ kind: 'race', race_profile: sprint.id }],
      },
    ],
  });
  await call(api, 'POST', `/api/evenings/${day.id}/begin`, {});
  const tv = await openContext(browser, base, undefined, true);
  await open(tv.page, viewPath('tv'));
  await command(api, { type: 'start' });
  await drive(api, watch, three, 5);
  await watch.until('the race to end', (s) => s.state === 'over');
  // Until the winner screen is in place.
  await sleep(1500);
  await camera.shot(
    tv.page,
    'race-control/race-views-winner.png',
    'the winner screen of a race with three drivers on the podium, a new track record and the table of the series',
  );
  await tv.context.close();
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');
  for (const path of [`/api/evenings/${day.id}`, `/api/series/${cup.id}`]) {
    const deleted = await api.delete(path);
    if (!deleted.ok()) fail(`DELETE ${path}: ${deleted.status()}`);
  }
}

/** Points of the series: 10-8-6-5-4-3-2-1, one more for the fastest lap and
 * the pole. */
const clubScheme = {
  points: [10, 8, 6, 5, 4, 3, 2, 1],
  linear: false,
  fastest_lap: 1,
  pole: 1,
  participation: 0,
};

/** The default race profile "laps-10", which the others are made from. */
async function defaultProfile(api: APIRequestContext): Promise<Record<string, unknown>> {
  const races = await call<{ id: string; profile: Record<string, unknown> }[]>(
    api,
    'GET',
    '/api/races',
  );
  const laps10 = races.find((race) => race.id === 'laps-10');
  if (laps10 === undefined) fail('The default race profile "laps-10" is missing.');
  return laps10.profile;
}

/** A new race profile: "laps-10" with `changes`; its id. */
async function newRaceProfile(api: APIRequestContext, changes: Record<string, unknown>) {
  const profile = { ...(await defaultProfile(api)), ...changes };
  return (await call<{ id: string }>(api, 'POST', '/api/races', profile)).id;
}

/** The id of the track profile `name`. */
async function trackNamed(api: APIRequestContext, name: string): Promise<string> {
  const tracks = await call<{ id: string; profile: { name: string } }[]>(api, 'GET', '/api/tracks');
  const found = tracks.find((track) => track.profile.name === name);
  if (found === undefined) fail(`The track profile "${name}" is missing.`);
  return found.id;
}

/** The id of the four-lane "Club track". */
const clubTrack = (api: APIRequestContext) => trackNamed(api, fourLanes.name);

/** The newest saved result of `kind` (`race`, `qualifying`, `meeting` for
 * the overall result of a race in heats …). */
async function newestResult(api: APIRequestContext, kind: string): Promise<number> {
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const found = results.find((result) => result.kind === kind);
  if (found === undefined) fail(`No saved result of kind ${kind}.`);
  return found.id;
}

/** Waits until the run is over, its result in place, and goes back to
 * setup. */
async function backToSetup(api: APIRequestContext, watch: RaceWatch) {
  await watch.until('the run to end', (s) => s.state === 'over');
  await sleep(1500);
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');
}

/** Puts the first four drivers on the four lanes of the club track, each
 * with a car of their own, under the race profile `race`. */
async function fourDrivers(seeded: Seeded, race: string) {
  const { api, driverIds, carIds } = seeded;
  await command(api, { type: 'select_track', id: await clubTrack(api) });
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: race });
  await command(api, { type: 'set_entrants', entrants: [] });
  for (const lane of [0, 1, 2, 3]) {
    await command(api, {
      type: 'assign_lane',
      lane,
      driver: driverIds[lane],
      car: carIds[lane],
      team: null,
      co_drivers: [],
    });
  }
}

/** The themes built into SlotPilot, by their id without `slotpilot-`. */
const builtinThemes = ['neon', 'scanner', 'masters-of-the-circuit'] as const;

/** The theme of the introduction's feature card on themes. */
const introTheme: (typeof builtinThemes)[number] = 'neon';

/** The picture of `design` in the built-in theme `theme` for the gallery of
 * the themes page. */
const themeFile = (theme: string, design: string, mode: 'light' | 'dark') =>
  `operations/themes/${theme}-${design}-${mode}.png`;

/** The README's pictures of two built-in themes, each a design in the
 * dark colour scheme: `readme-theme-<theme>-<design>.png`. */
const readmeThemes = [
  { theme: 'neon', design: 'tv' },
  { theme: 'masters-of-the-circuit', design: 'sport' },
] as const satisfies readonly { theme: (typeof builtinThemes)[number]; design: BuiltinViewName }[];

/** The README's big picture and GitHub's social preview, the sports
 * gauges of four lanes with the phone view in front, and the README's
 * pictures of themes (`readmeThemes`): a race in which the
 * cars burn fuel fast and lane 2 has stopped to refuel, so the needles,
 * the fuel gauges and the lap counts all differ. Returns the race's
 * result. */
async function endurance(
  browser: Browser,
  base: string,
  camera: Camera,
  seeded: Seeded,
): Promise<number> {
  const { api, watch, dataDir } = seeded;
  const fuel = (await defaultProfile(api)).fuel as Record<string, unknown>;
  const race = await newRaceProfile(api, {
    name: 'Endurance',
    mode: { kind: 'laps', laps: 16 },
    fuel: { ...fuel, consumption_per_lap: 6, delay_s: 1, refuel: { mode: 'rate', per_second: 25 } },
  });
  await fourDrivers(seeded, race);
  // The club's own race view, made of blocks, for the handbook's page of
  // layouts; gone again after the race (`layoutPages` makes it anew).
  const layoutId = await makeLayout(api, 'Club night', exampleLayout, exampleImages);
  // The example plugin, switched on, with its view and a layout with its
  // block, for the handbook's pages of plugins; gone again after the race
  // (`pluginPages` uploads it anew).
  await installExamplePlugin(api, dataDir);
  const pluginLayoutId = await makeLayout(api, 'Plugin example', pluginBlockLayout);
  const wide = { width: 1600, height: 900 };
  const displays = [
    await openDisplay(browser, base, `${viewPath('sport')}?mode=light`, wide),
    await openDisplay(browser, base, `${viewPath('sport')}?mode=dark`, wide),
    await openDisplay(
      browser,
      base,
      `${viewPath('phone')}?lanes=1,2&mode=dark`,
      { width: 390, height: 780 },
      { phone: true },
    ),
  ];
  const wanted = camera.wantsReadme('readme-hero.png') || camera.wantsReadme('social-preview.png');
  let shots: Buffer[] = [];
  // Each design but the bracket (see heatsAndBracket) in the light and the
  // dark colour scheme, the phone-sized ones on a phone, all taken at one moment;
  // and the start lights on the TV big screen.
  const designs: { file: string; display: Awaited<ReturnType<typeof openDisplay>> }[] = [];
  for (const [design, query] of galleryViews) {
    const phone = design === 'phone' || design === 'chaos';
    for (const mode of ['light', 'dark'] as const) {
      const display = await openDisplay(
        browser,
        base,
        `${viewPath(design)}?mode=${mode}${query}`,
        phone ? { width: 390, height: 780 } : designSize,
        { phone, colorScheme: mode },
      );
      // The chaos button opens on its "Tap to arm" screen.
      if (design === 'chaos') await display.page.locator('.arm-screen button').click();
      designs.push({ file: `race-control/design-${design}-${mode}.png`, display });
    }
  }
  for (const mode of ['light', 'dark'] as const) {
    const display = await openDisplay(
      browser,
      base,
      `${packageViewPath(layoutId)}?mode=${mode}`,
      designSize,
      { colorScheme: mode },
    );
    designs.push({ file: `race-control/own-layout-${mode}.png`, display });
  }
  const pluginView = await openDisplay(
    browser,
    base,
    `${packageViewPath(examplePluginId)}?mode=dark`,
    designSize,
  );
  designs.push({ file: 'operations/plugin-board-view.png', display: pluginView });
  designs.push({
    file: 'operations/plugin-news-block.png',
    display: await openDisplay(
      browser,
      base,
      `${packageViewPath(pluginLayoutId)}?mode=light`,
      designSize,
      { colorScheme: 'light' },
    ),
  });
  // The TV big screen and the sports gauges in each built-in theme, light
  // and dark, chosen by the link as for one display; opened only if wanted.
  for (const theme of builtinThemes) {
    for (const design of ['tv', 'sport'] as const) {
      for (const mode of ['light', 'dark'] as const) {
        const file = themeFile(theme, design, mode);
        const card = theme === introTheme && design === 'tv' && mode === 'dark';
        if (!file.includes(filter) && !(card && 'intro/themes.png'.includes(filter))) continue;
        const display = await openDisplay(
          browser,
          base,
          `${viewPath(design)}?mode=${mode}&theme=slotpilot-${theme}`,
          designSize,
          { colorScheme: mode },
        );
        designs.push({ file, display });
      }
    }
  }
  // The README's pictures of themes, in its wide window, chosen by the
  // link too; taken at the same moment as the gallery.
  const themed: { name: string; display: Awaited<ReturnType<typeof openDisplay>> }[] = [];
  for (const { theme, design } of readmeThemes) {
    const name = `theme-${theme}-${design}`;
    if (!camera.wantsReadme(`readme-${name}.png`)) continue;
    const path = `${viewPath(design)}?mode=dark&theme=slotpilot-${theme}`;
    themed.push({ name, display: await openDisplay(browser, base, path, wide) });
  }
  await command(api, { type: 'start' });
  await watch.until('three red lights', (s) => (s.start_lights?.red ?? 0) >= 3);
  await camera.picture(designs[0].display.page, 'race-control/start-lights.png');
  const cars = [
    { lane: 0, lapMs: 3000 },
    { lane: 1, lapMs: 3250 },
    { lane: 2, lapMs: 3450 },
    { lane: 3, lapMs: 3750 },
  ];
  await drive(api, watch, cars, 16, {
    stop: (lane, pass) => (lane === 1 && pass === 7 ? 3000 : 0),
    onLap: async (lane, laps) => {
      // Light, dark and phone at the same moment, a while before the next
      // pass, so both halves of the big screen line up.
      if (wanted && lane === 0 && laps === 11) {
        shots = await camera.together(displays.map((display) => display.page));
      }
      if (lane === 0 && laps === 8) {
        await camera.pictures(designs.map(({ file, display }) => ({ file, page: display.page })));
        for (const { name, display } of themed) await camera.readme(display.page, name);
        const card = designs.find(({ file }) => file === themeFile(introTheme, 'tv', 'dark'));
        if (card !== undefined) {
          await camera.intro(card.display.page, 'themes', {
            window: designSize,
            around: ['.view-head .title', '.cards > :nth-child(1)'],
          });
        }
        // The example plugin's lap board, whole, in the cards' shape.
        await camera.intro(pluginView.page, 'plugins', {
          window: { width: 1280, height: 800 },
          around: ['.board-view'],
          pad: 0,
        });
      }
    },
  });
  for (const display of [
    ...displays,
    ...designs.map((d) => d.display),
    ...themed.map((t) => t.display),
  ]) {
    await display.context.close();
  }
  for (const id of [layoutId, pluginLayoutId, examplePlugin].map(packageOf)) {
    const deleted = await api.delete(`/api/extensions/${id}`);
    if (!deleted.ok()) fail(`DELETE /api/extensions/${id}: ${deleted.status()}`);
  }
  await backToSetup(api, watch);
  if (shots.length === 3) {
    const [light, dark, phone] = shots.map(
      (shot) => `data:image/png;base64,${shot.toString('base64')}`,
    );
    await camera.compose(browser, 'readme-hero.png', heroPage(light, dark, phone), {
      width: 1600,
      height: 980,
    });
    await camera.compose(browser, 'social-preview.png', socialPage(light, dark, phone), {
      width: 1280,
      height: 640,
    });
  }
  return newestResult(api, 'race');
}

/** The big screen, half light and half dark along a diagonal: the two
 * pictures stacked, the light one cut off below the seam. */
const bigScreen = (light: string, dark: string) => `<div class="screen">
<img src="${dark}"><img class="light" src="${light}"><div class="seam"></div></div>`;

/** Styles of the big screen and the phone in front of it. */
const screenStyle = `
.screen{position:absolute;overflow:hidden;border-radius:14px;border:1px solid #30363d;box-shadow:0 24px 70px rgba(0,0,0,.6);aspect-ratio:16/9}
.screen img{position:absolute;inset:0;width:100%;height:100%;display:block}
.screen .light{clip-path:polygon(0 0,62% 0,38% 100%,0 100%)}
.screen .seam{position:absolute;inset:0;background:rgba(255,255,255,.55);clip-path:polygon(calc(62% - 1px) 0,calc(62% + 1px) 0,calc(38% + 1px) 100%,calc(38% - 1px) 100%)}
.phone{position:absolute;border:3px solid #30363d;box-shadow:0 18px 48px rgba(0,0,0,.7);display:block}`;

/** The README's big picture: the big screen and the phone in front at the
 * lower right, on a dark background, without text. */
const heroPage = (light: string, dark: string, phone: string) => `<!DOCTYPE html>
<html><head><meta charset="utf-8"><style>
html,body{margin:0;width:1600px;height:980px;overflow:hidden}
body{position:relative;background:radial-gradient(ellipse at 30% 20%,#1d2633 0%,#0d1117 65%)}
${screenStyle}
.screen{left:40px;top:40px;width:1340px}
.phone{left:1262px;top:330px;width:300px;border-radius:30px}
</style></head><body>${bigScreen(light, dark)}<img class="phone" src="${phone}"></body></html>`;

/** GitHub's social preview, 1280×640: the logo, the tagline and the
 * systems on the left, the big screen and the phone on the right. */
const socialPage = (light: string, dark: string, phone: string) => {
  const logo = readFileSync(join(repoDir, 'assets', 'logo-dark.png')).toString('base64');
  return `<!DOCTYPE html>
<html><head><meta charset="utf-8"><style>
html,body{margin:0;width:1280px;height:640px;overflow:hidden}
body{position:relative;background:radial-gradient(ellipse at 20% 10%,#1d2633 0%,#0d1117 60%);font-family:"Inter","DejaVu Sans",sans-serif;color:#e6edf3}
.logo{position:absolute;left:64px;top:70px;width:520px}
.tag{position:absolute;left:68px;top:235px;width:500px;font-size:32px;line-height:1.25;font-weight:700}
.sub{position:absolute;left:68px;top:370px;width:480px;font-size:22px;line-height:1.45;color:#9da7b3}
.foot{position:absolute;left:68px;bottom:56px;font-size:19px;color:#7d8590}
${screenStyle}
.screen{left:620px;top:95px;width:620px;border-radius:12px}
.phone{left:1080px;top:250px;width:160px;border-radius:18px}
</style></head><body>
<img class="logo" src="data:image/png;base64,${logo}">
<div class="tag">Open-source race management for <span style="white-space:nowrap">slot-car</span> tracks</div>
<div class="sub">Lap counting, race control and live race views in any browser. Local, no cloud.</div>
<div class="foot">Windows · macOS · Linux · Raspberry Pi</div>
${bigScreen(light, dark)}<img class="phone" src="${phone}">
</body></html>`;
};

/** A race in heats with six drivers on four lanes: its setup and the
 * results list after it; then the first duel of a tournament bracket,
 * which is discarded. Returns the overall result of the race in heats. */
async function heatsAndBracket(
  browser: Browser,
  base: string,
  camera: Camera,
  seeded: Seeded,
): Promise<number> {
  const { api, page, watch, driverIds, carIds } = seeded;
  const moreCars = [];
  for (const car of [
    { name: 'Silver Fox', maker: 'Acme', model: 'GT3 Coupé', class: 'GT3', scale: 32 },
    { name: 'Orange Flash', maker: 'Rapido', model: 'GT Sport', class: 'GT3', scale: 32 },
  ]) {
    moreCars.push((await call<{ id: number }>(api, 'POST', '/api/cars', car)).id);
  }
  const allCars = [...carIds, ...moreCars];
  const entrants = driverIds.map((driver, i) => ({ driver, car: allCars[i] }));
  const heats = await newRaceProfile(api, {
    name: 'Heats and final',
    mode: { kind: 'laps', laps: 3 },
    meeting: { format: 'heats_and_final', seeding: 'spread' },
  });
  await command(api, { type: 'select_track', id: await clubTrack(api) });
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: heats });
  await command(api, { type: 'set_entrants', entrants });
  await command(api, { type: 'set_start_order', order: 'manual' });
  await open(page, '/');
  await camera.shot(
    page,
    'race-control/heats-setup.png',
    'Race page in setup of a race in heats, with the drivers, start order and heat plan',
    { width: raceWidth, height: 1000 },
  );
  await command(api, { type: 'start' });
  for (let heat = 1; ; heat += 1) {
    await driveSeated(api, watch, driverIds, 3);
    await watch.until('the heat to end', (s) => s.state === 'between_runs' || s.state === 'over');
    if (watch.snapshot?.state === 'over') break;
    if (heat === 1) {
      await camera.shot(
        page,
        'race-control/heats-between.png',
        'Race page between two heats, with the heat plan, the last heat and the overall standings',
        { width: raceWidth, height: 1020 },
      );
    }
    await command(api, { type: 'start' });
  }
  await backToSetup(api, watch);
  const overall = await newestResult(api, 'meeting');
  await open(page, '/results');
  await camera.shot(
    page,
    'race-control/results-list.png',
    'Public → Results, the list with a race in heats and its overall result',
  );

  const bracket = await newRaceProfile(api, {
    name: 'Knock-out cup',
    mode: { kind: 'laps', laps: 5 },
    meeting: { format: 'bracket' },
  });
  await command(api, { type: 'select_race', id: bracket });
  await command(api, { type: 'set_entrants', entrants });
  await command(api, { type: 'set_start_order', order: 'manual' });
  await open(page, '/');
  const bracketViews: { file: string; display: Awaited<ReturnType<typeof openDisplay>> }[] = [];
  for (const mode of ['light', 'dark'] as const) {
    const display = await openDisplay(
      browser,
      base,
      `${viewPath('bracket')}?mode=${mode}`,
      designSize,
      {
        colorScheme: mode,
      },
    );
    bracketViews.push({ file: `race-control/design-bracket-${mode}.png`, display });
  }
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 5, {
    onLap: async (lane, laps) => {
      if (lane !== 0 || laps !== 3) return;
      await camera.shot(
        page,
        'race-control/heats-bracket.png',
        'Race page with the tournament bracket panel during a duel',
        // Tall enough that the panel lies below race control's bar, which
        // stays at the top while the page scrolls.
        { element: 'section.bracket-panel', height: 1800 },
      );
      await camera.pictures(
        bracketViews.map(({ file, display }) => ({ file, page: display.page })),
      );
    },
  });
  for (const { display } of bracketViews) await display.context.close();
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');
  return overall;
}

/** A race with tire wear in which race control calls rain. Returns its
 * result. */
async function wetAndDry(camera: Camera, seeded: Seeded): Promise<number> {
  const { api, page, watch, driverIds } = seeded;
  const race = await newRaceProfile(api, {
    name: 'Wet and dry',
    mode: { kind: 'laps', laps: 12 },
    tires: { wear_per_lap: 5, change_s: 3 },
    rain: { warning_s: 4, random: null },
  });
  await fourDrivers(seeded, race);
  await open(page, '/');
  const view = await page.context().newPage();
  await view.setViewportSize(designSize);
  await open(view, viewPath('tv'));
  await command(api, { type: 'start' });
  let called = false;
  let opened = false;
  await driveSeated(api, watch, driverIds, 12, {
    onLap: async (lane, laps) => {
      if (lane !== 0) return;
      if (laps === 2 && !opened) {
        opened = true;
        await view.getByRole('button', { name: 'Controls' }).click();
        await camera.shot(
          view,
          'race-control/race-view-controls.png',
          'race view during a run, logged in as race control, with the buttons brought out by Controls',
          designSize,
        );
        await view.close();
      }
      if (laps === 3 && !called) {
        called = true;
        await command(api, { type: 'weather', rain: true });
      }
      if (laps === 7) {
        await camera.shot(
          page,
          'race-control/fuel-rain.png',
          'Race page during rain, with the weather banner, the Dry button and the tire column',
          { width: 1600, height: 900 },
        );
        await camera.intro(page, 'fuel-rain', {
          // The rain badge, all of race control's buttons with Dry among
          // them, and the first two lanes whole: their penalties for
          // slicks in the rain, the fuel and the tire bars.
          window: { width: 1300, height: 1000 },
          around: [
            '.state-badge.weather',
            'nav.controls',
            '.race-run .standings > table tbody tr:nth-child(2)',
          ],
        });
      }
    },
  });
  await backToSetup(api, watch);
  return newestResult(api, 'race');
}

/** A short time race ending with the metre lap: race control's entry once
 * the time is up, typed in, then discarded, so no later picture shows the
 * race. */
async function metreLap(camera: Camera, seeded: Seeded) {
  const { api, page, watch, driverIds } = seeded;
  const race = await newRaceProfile(api, {
    name: 'Time race',
    mode: { kind: 'time', duration_s: 20 },
    time_end: 'metre_lap',
  });
  await fourDrivers(seeded, race);
  await open(page, '/');
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, Number.MAX_SAFE_INTEGER);
  await watch.until('the metre laps', (s) => s.state === 'metre_laps');
  const fields = page.locator('section.metre-laps input');
  for (const [lane, marks] of ['47', '112', '8', ''].entries()) {
    await fields.nth(lane).fill(marks);
  }
  await camera.shot(
    page,
    'race-control/metre-lap.png',
    'Race page once the time of a race ending with the metre lap is up, the Metre lap box with the marks typed in',
    { width: raceWidth, element: 'section.metre-laps' },
  );
  const view = await page.context().newPage();
  await view.setViewportSize(designSize);
  await open(view, viewPath('tv'));
  const dialog = view.getByRole('dialog', { name: 'Metre lap' });
  for (const [lane, marks] of ['47', '112', '8', ''].entries()) {
    await dialog.locator('input').nth(lane).fill(marks);
  }
  await camera.shot(
    view,
    'race-control/metre-lap-view.png',
    'race view with the Metre lap dialog, logged in as race control, the marks typed in',
    designSize,
  );
  await view.close();
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');
}

/** A race of three teams of two whose drivers change at the pit stop: one
 * change due, as its car has not stopped yet, the others, made by hand a
 * while ago, still counting down; the dialog for it over a race view. The
 * race is discarded and the two teams made for it are deleted, so no later
 * picture shows them. */
async function driverChange(camera: Camera, seeded: Seeded) {
  const { api, page, watch, driverIds, carIds, team } = seeded;
  const race = await newRaceProfile(api, {
    name: 'Team race',
    mode: { kind: 'laps', laps: 30 },
    driver_changes: { plan: { every_s: 20, warn_s: 15 }, procedure: { kind: 'pit' } },
  });
  const made: number[] = [];
  for (const [name, short, members] of [
    ['Early Birds', 'EAR', [0, 1]],
    ['Pit Foxes', 'FOX', [2, 3]],
  ] as const) {
    const { id } = await call<{ id: number }>(api, 'POST', '/api/teams', {
      name,
      short_name: short,
      members: members.map((i) => driverIds[i]),
    });
    made.push(id);
  }
  // Three lanes, one for each team (`podium`).
  await command(api, { type: 'select_track', id: await trackNamed(api, 'Short track') });
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: race });
  await command(api, { type: 'set_entrants', entrants: [] });
  for (const [lane, crew] of [
    { team: made[0], drivers: [0, 1] },
    { team, drivers: [4, 5] },
    { team: made[1], drivers: [2, 3] },
  ].entries()) {
    await command(api, {
      type: 'assign_lane',
      lane,
      driver: driverIds[crew.drivers[0]],
      car: carIds[lane],
      team: crew.team,
      co_drivers: [driverIds[crew.drivers[1]]],
    });
  }
  const view = await page.context().newPage();
  await view.setViewportSize(designSize);
  await open(view, viewPath('tv'));
  await command(api, { type: 'start' });
  let taken = false;
  await driveSeated(api, watch, driverIds, 30, {
    halt: () => taken,
    onLap: async (lane, laps) => {
      if (lane === 0 && laps === 3) {
        await command(api, { type: 'change_driver', lane, driver: driverIds[1] });
      }
      if (lane === 2 && laps === 4) {
        await command(api, { type: 'change_driver', lane, driver: driverIds[3] });
      }
      if (lane !== 1 || laps !== 7) return;
      await view.getByRole('button', { name: 'Driver change due' }).click();
      await view.locator('.driver-change-dialog .lane.due').waitFor();
      await camera.shot(
        view,
        'race-control/race-view-driver-change.png',
        'the dialog for a driver change over a race view during a team race',
        designSize,
      );
      taken = true;
    },
  });
  await view.close();
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');
  await command(api, { type: 'set_entrants', entrants: [] });
  for (const id of made) {
    const deleted = await api.delete(`/api/teams/${id}`);
    if (!deleted.ok()) fail(`DELETE /api/teams/${id}: ${deleted.status()}`);
  }
}

/** A car for each driver: those of the first four, then the others. */
async function carsForAll(api: APIRequestContext, carIds: number[]): Promise<number[]> {
  const cars = await call<{ id: number }[]>(api, 'GET', '/api/cars');
  return [...carIds, ...cars.map(({ id }) => id).filter((id) => !carIds.includes(id))];
}

/** Six drivers on four lanes: a qualifying in groups, in setup and between
 * its groups, and a practice in which they take turns, on the race page and
 * in the dialog of a race view. Both are discarded,
 * so no later picture shows them. */
async function groupsAndTurns(camera: Camera, seeded: Seeded) {
  const { api, page, watch, driverIds, carIds } = seeded;
  const race = await newRaceProfile(api, {
    name: 'Club evening in groups',
    qualifying: { format: 'simultaneous', length: { kind: 'laps', laps: 3 } },
  });
  const allCars = await carsForAll(api, carIds);
  await command(api, { type: 'select_track', id: await clubTrack(api) });
  await command(api, { type: 'select_kind', kind: 'qualifying' });
  await command(api, { type: 'select_race', id: race });
  await command(api, {
    type: 'set_entrants',
    entrants: driverIds.map((driver, i) => ({ driver, car: allCars[i] })),
  });
  await open(page, '/');
  await camera.shot(
    page,
    'race-control/qualifying-groups-setup.png',
    'Race page in setup of a qualifying with more drivers than lanes, with the groups drawn',
    { width: raceWidth, height: 1100 },
  );
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 3);
  await watch.until('the group to end', (s) => s.state === 'between_runs');
  await sleep(500);
  await camera.shot(
    page,
    'race-control/qualifying-groups-between.png',
    'Race page between two groups of a qualifying, with Start group 2 and the overall standings',
    { width: raceWidth, height: 980 },
  );
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');

  await command(api, { type: 'select_kind', kind: 'practice' });
  for (const lane of [0, 1, 2, 3]) {
    await command(api, { type: 'place_entrant', driver: driverIds[lane], lane });
  }
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 3);
  await command(api, { type: 'place_entrant', driver: driverIds[4], lane: 1 });
  await sleep(300);
  await driveSeated(api, watch, driverIds, 5);
  await camera.shot(
    page,
    'race-control/practice-turns.png',
    'Race page during a practice with more drivers than lanes, with those waiting and the overall standings',
    { width: raceWidth, height: 1220 },
  );
  const view = await page.context().newPage();
  await view.setViewportSize(designSize);
  await open(view, viewPath('tv'));
  await driveSeated(api, watch, driverIds, 7);
  await view.getByRole('button', { name: 'Controls' }).click();
  await view.getByRole('button', { name: /^Drivers · 2 waiting/ }).click();
  await view.getByRole('dialog', { name: 'Drivers' }).waitFor();
  await camera.shot(
    view,
    'race-control/race-view-drivers.png',
    'the Drivers dialog over a race view during a practice, with a driver without a lane',
    designSize,
  );
  await view.close();
  await command(api, { type: 'discard' });
  await watch.until('setup', (s) => s.state === 'setup');
}

/** A race evening from a template of practice, qualifying and race: the
 * template, the plan on the race page and the overview. Returns the
 * results of its race and qualifying and its race profile. */
async function raceEvening(camera: Camera, seeded: Seeded) {
  const { api, page, watch, driverIds } = seeded;
  const race = await newRaceProfile(api, {
    name: 'Club evening',
    mode: { kind: 'laps', laps: 6 },
    qualifying: { format: 'simultaneous', length: { kind: 'laps', laps: 3 } },
  });
  const template = await call<{ id: number }>(api, 'POST', '/api/evenings/templates', {
    name: 'Club evening',
    sections: ['practice', 'qualifying', 'race'].map((kind) => ({ kind, race_profile: race })),
  });
  await open(page, `/race-days/plans/${template.id}/edit`);
  await camera.shot(
    page,
    'race-control/race-evenings-template.png',
    'form of a stored plan with three sections',
    { height: 940 },
  );
  await fourDrivers(seeded, race);
  const evening = await call<{ id: number }>(api, 'POST', '/api/evenings', {
    template: template.id,
    name: 'Thursday club night',
  });
  await watch.until('the practice to be set up', (s) => s.state === 'setup');
  await sleep(500);
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 3);
  await command(api, { type: 'end' });
  await backToSetup(api, watch);
  await sleep(500);
  await open(page, '/');
  await camera.shot(
    page,
    'race-control/race-evenings-plan.png',
    'Race page with the race day below the choices of the race',
    { width: raceWidth, height: 1060 },
  );
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 3);
  await backToSetup(api, watch);
  const qualifying = await newestResult(api, 'qualifying');
  await sleep(500);
  await command(api, { type: 'start' });
  await driveSeated(api, watch, driverIds, 6);
  await backToSetup(api, watch);
  // Its last section driven, the evening closed by itself.
  const result = await newestResult(api, 'race');
  await open(page, `/race-days/dates/${evening.id}/view`);
  await camera.shot(
    page,
    'race-control/race-evenings-overview.png',
    'evening overview with place, section columns, pole and best lap',
    { height: 900 },
  );
  await camera.intro(page, 'evenings', {
    window: { width: 1000, height: 900 },
    // Up to the qualifying; the race's column is cut off.
    around: [
      'section.evening article.sheet > h2',
      'table.overview tbody tr:last-child td:nth-child(5)',
    ],
  });
  // Something else set up for a moment, so that the race views opened later
  // show themselves and the slide show, not the day just closed.
  await command(api, { type: 'select_race', id: 'laps-10' });
  await command(api, { type: 'select_race', id: race });
  return { race: result, qualifying, profile: race };
}

interface SeriesRound {
  id: number;
  date: string | null;
  track: string | null;
  race: number | null;
}

/** A driver series of the races driven above, the qualifying of the last
 * one for the pole, and two rounds still ahead: its page, the list of race
 * days, the attendance page of the next one and the form of another series.
 * Its race days drive the race profile `profile`. */
async function series(
  camera: Camera,
  seeded: Seeded,
  races: number[],
  qualifying: number,
  profile: string,
) {
  const { api, page, driverIds, carIds } = seeded;
  const made = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Club Cup 2026/27',
    kind: 'drivers',
    scheme: clubScheme,
    drop_results: 1,
    tie_break: 'places',
  });
  const path = `/api/series/${made.id}`;
  let rounds: SeriesRound[] = [];
  for (const result of races) {
    rounds = (await call<{ rounds: SeriesRound[] }>(api, 'POST', `${path}/assign`, { result }))
      .rounds;
  }
  const inDays = (days: number) =>
    new Date(Date.now() + days * 86_400_000).toISOString().slice(0, 10);
  const names = ['Endurance', 'Heats night', 'Wet and dry', 'Club evening'];
  for (const [i, result] of races.entries()) {
    const round = rounds.find((r) => r.race === result);
    if (round === undefined) fail(`Result ${result} is in no round.`);
    await call(api, 'PUT', `${path}/rounds/${round.id}`, {
      name: names[i],
      // As if a month lay between them.
      date: inDays(-28 * (races.length - 1 - i)),
      track: round.track,
    });
    if (i === races.length - 1) {
      await call(api, 'POST', `${path}/assign`, { result: qualifying, round: round.id });
    }
  }
  const track = await clubTrack(api);
  await call(api, 'POST', `${path}/rounds`, { name: 'Winter classic', date: inDays(35), track });
  await call(api, 'POST', `${path}/rounds`, { name: 'Season finale', date: inDays(63), track });
  const seriesCars = await carsForAll(api, carIds);
  await call(api, 'PUT', `${path}/entrants`, {
    entrants: driverIds.map((driver, i) => ({ driver, car: seriesCars[i] })),
  });
  const plan = ['practice', 'qualifying', 'race'].map((kind) => ({ kind, race_profile: profile }));
  await call(api, 'PUT', `${path}/plan`, { plan });
  await open(page, `/race-days/series/${made.id}/view`);
  await camera.shot(
    page,
    'race-control/heats-series.png',
    'page of a series with standings and race days',
    {
      height: 1240,
    },
  );
  await open(page, '/race-days/dates');
  await camera.shot(
    page,
    'race-control/race-days-dates.png',
    'list of race days, those ahead and those over',
  );
  const days = await call<{ id: number; status: string; name: string; title: string }[]>(
    api,
    'GET',
    '/api/evenings',
  );
  const assigned = days.find((day) => day.title.includes('Heats night'));
  if (assigned === undefined) fail('The race day "Heats night" is missing.');
  await open(page, `/race-days/dates/${assigned.id}/view`);
  await camera.shot(
    page,
    'race-control/race-days-assigned.png',
    'page of a race day done by an assigned result, with the result and the table of the series',
  );
  const next = days.find((day) => day.status === 'planned' && day.title.includes('Winter classic'));
  if (next === undefined) fail('The race day "Winter classic" is missing.');
  await open(page, `/race-days/dates/${next.id}/start`);
  await page.getByRole('checkbox', { name: 'Tom Okafor is there' }).uncheck();
  await camera.shot(
    page,
    'race-control/race-days-attendance.png',
    'attendance page of a race day with one driver missing',
    { height: 1200 },
  );
  await newSeries(camera, page, driverIds.length, track);
}

/** The next race day of the series driven with four of its drivers, as a
 * display without a login shows it once it is closed: who won, the overview,
 * the table of the series and the race day after it. */
async function finishedDay(
  browser: Browser,
  base: string,
  camera: Camera,
  api: APIRequestContext,
  driverIds: number[],
) {
  const days = await call<{ id: number; status: string; title: string }[]>(
    api,
    'GET',
    '/api/evenings',
  );
  const day = days.find(
    ({ status, title }) => status === 'planned' && title.includes('Winter classic'),
  );
  if (day === undefined) fail('The race day "Winter classic" is missing.');
  const cars = await call<{ id: number }[]>(api, 'GET', '/api/cars');
  const watch = new RaceWatch(base);
  try {
    await call(api, 'POST', `/api/evenings/${day.id}/begin`, {
      entrants: [0, 1, 2, 4].map((i) => ({ driver: driverIds[i], car: cars[i].id })),
    });
    await watch.until('the practice to be set up', (s) => s.state === 'setup');
    const display = await openDisplay(browser, base, `${viewPath('tv')}?mode=light`, designSize, {
      still: true,
      colorScheme: 'light',
    });
    await sleep(500);
    await command(api, { type: 'start' });
    await driveSeated(api, watch, driverIds, 3);
    await command(api, { type: 'end' });
    await backToSetup(api, watch);
    await sleep(500);
    await command(api, { type: 'start' });
    await driveSeated(api, watch, driverIds, 3);
    await backToSetup(api, watch);
    await sleep(500);
    await command(api, { type: 'start' });
    // Mia, the fastest, stands for a while, so that another driver wins.
    await driveSeated(api, watch, driverIds, 6, {
      stop: (lane, pass) => (lane === 0 && pass === 3 ? 2000 : 0),
    });
    await backToSetup(api, watch);
    await display.page.getByText('Next race day:').waitFor();
    await sleep(500);
    await camera.shot(
      display.page,
      'race-control/race-view-day-finished.png',
      'the finished race day on a display, with the overview, the table of the series and the next race day',
      designSize,
    );
    await display.context.close();
  } finally {
    watch.close();
  }
}

/** The form of a new series, filled in and not saved; its plan is the
 * stored one. */
async function newSeries(camera: Camera, page: Page, drivers: number, track: string) {
  await open(page, '/race-days/series/new');
  await page.getByLabel('Name', { exact: true }).fill('Winter Cup 2027');
  await page.getByRole('button', { name: 'Whole club' }).click();
  await page
    .locator('.entrants tbody tr')
    .nth(drivers - 1)
    .waitFor();
  await page.getByLabel('First date').fill('2027-01-14');
  await page.getByLabel('Rhythm', { exact: true }).selectOption('monthly');
  await page.getByLabel('Number').fill('4');
  await page.getByLabel('Track for all').selectOption(track);
  await page.getByRole('button', { name: 'Enter 4 dates' }).click();
  await page.evaluate('window.scrollTo(0, 0)');
  await camera.shot(
    page,
    'race-control/race-days-new-series.png',
    'form of a new series, filled in',
    { height: 1540 },
  );
}

/** Pages of administrators and race control that need no run. */
async function adminPages(camera: Camera, api: APIRequestContext, page: Page, dataDir: string) {
  await open(page, '/view');
  await page.getByRole('tab', { name: 'Set up a view' }).click();
  await camera.shot(
    page,
    'race-control/race-views-chooser.png',
    'Displays → Set up a display, tab Set up a view, with the design tiles, lanes and the actions column',
  );

  // The time race of the defaults, so the picture shows At time end too.
  await open(page, '/race-profiles/time-5min/edit');
  await page.getByRole('tab', { name: 'Race', exact: true }).click();
  await camera.shot(
    page,
    'race-control/race-profile-race.png',
    'race profile editor, Race tab of a time race',
  );

  await open(page, `/track-profiles/${await clubTrack(api)}/edit`);
  await camera.shot(
    page,
    'race-control/track-profile-general.png',
    'track profile editor, General tab with name, grid, bouncing sensors and logo',
  );
  await ledLight(camera, api, page);
  await slideShow(camera, api, page);
  await lapLog(camera, page);

  await open(page, '/users');
  await camera.shot(
    page,
    'operations/users.png',
    'Admin → Users, the list with the role selection and the row buttons',
  );
  await open(page, '/api-tokens/new');
  await page.getByLabel('Name').fill('Stream overlay');
  await page.getByRole('button', { name: 'Save' }).click();
  await settle(page);
  await camera.shot(
    page,
    'operations/api-token-created.png',
    'Admin → API tokens, right after creating a token, with the token shown once and the example call',
    { retouch: true },
  );

  await extensionsPage(camera, api, page, dataDir);
  await certificateDesigns(camera, api, page, dataDir);
  await layoutPages(camera, api, page, dataDir);
  await pluginPages(camera, api, page, dataDir);

  await browserSettings(camera, api, page);
  await resultSettings(camera, api, page);
  await open(page, '/service');
  await camera.shot(
    page,
    'operations/service-page.png',
    'Service page with status, the restart and stop buttons and the log',
    { retouch: true },
  );
  await camera.shot(
    page,
    'operations/logs-service-log.png',
    'Admin → Tools → Service, the Log box with a few lines',
    { element: 'section.panel:has(.log-box)', retouch: true },
  );

  await call(api, 'POST', '/api/backup/auto/run');
  await open(page, '/backup');
  await page.getByRole('tab', { name: 'Automatic backups' }).click();
  await camera.shot(
    page,
    'operations/backup-automatic.png',
    'Admin → Tools → Backup, tab Automatic backups, with the status lines and the settings',
    { retouch: true },
  );
  const backup = await api.get('/api/backup');
  if (!backup.ok()) fail(`GET /api/backup: ${backup.status()}`);
  await page.getByRole('tab', { name: 'Restore' }).click();
  await page.locator('input[type=file]').setInputFiles({
    name: 'slotpilot-backup.zip',
    mimeType: 'application/zip',
    buffer: await backup.body(),
  });
  await camera.shot(
    page,
    'operations/backup-restore.png',
    "Admin → Tools → Backup, tab Restore, with a file chosen and the list of the service's own backups",
  );

  await dataImport(camera, api, page, dataDir);

  // After the service page and its log, which would show the device's
  // connection.
  await osrpShots(camera, api, page);

  // After the backups, which would carry the voice.
  await speechSettings(camera, api, page);

  // A guest waiting in the sign-up.
  // Last, since every page shows a banner while a sign-up waits.
  await call(api, 'PUT', '/api/signups/wifi', {
    wifi: { name: 'Club Racing', password: 'pit-lane-2026' },
  });
  const desk = await call<{ key: string }>(api, 'POST', '/api/signups/open', { hours: 4 });
  const signup = await api.post(`/api/signup?key=${encodeURIComponent(desk.key)}`, {
    multipart: {
      data: JSON.stringify({
        first_name: 'Lena',
        last_name: 'Vogt',
        car: { kind: 'new', maker: 'Rapido', model: 'Rally 90' },
      }),
    },
  });
  if (!signup.ok()) fail(`POST /api/signup: ${signup.status()} ${await signup.text()}`);
  await open(page, '/signups');
  await camera.shot(
    page,
    'race-control/guest-sign-up.png',
    'Race control → Sign-up, open, with the two QR codes and one sign-up waiting',
    { height: 1060 },
  );
  await camera.intro(page, 'sign-up', {
    window: { width: 1000, height: 1100 },
    around: ['.signup-poster'],
  });
}

/** The Browser settings page with two presets, the start page and one of
 * them ticked. Afterwards the setting is as before and the presets are
 * gone. */
/** The data import with the files of the made-up club of
 * `slotpilot_import::fake`, whose names are all invented; undone at the end,
 * so the later pictures do not show the club. */
async function dataImport(camera: Camera, api: APIRequestContext, page: Page, dataDir: string) {
  const folder = join(dataDir, 'made-up-club');
  const written = spawnSync(
    'cargo',
    [
      ...['run', '-p', 'slotpilot-import', '--features', 'fake', '--example', 'fake_club'],
      ...['--', folder],
    ],
    { cwd: repoDir, stdio: 'inherit' },
  );
  if (written.status !== 0) fail('The files of the made-up club could not be written.');
  const next = page.getByRole('button', { name: 'Next' });
  await open(page, '/data-import/new');
  await page.getByRole('radio').first().check();
  await next.click();
  await page.locator('input[webkitdirectory]').setInputFiles(folder);
  await page.getByText('Uploaded:').waitFor();
  await next.click();
  await page.locator('table[aria-busy="false"]').first().waitFor();
  await settle(page);
  await camera.shot(
    page,
    'operations/data-import-choice.png',
    'Admin → System → Data import, the step Choice with the kinds, the filters and the races',
    { element: '.panel.editor' },
  );
  await next.click();
  await page.getByText('Who is who?').waitFor();
  await camera.shot(
    page,
    'operations/data-import-names.png',
    'Admin → System → Data import, the step Mapping with the names and a track',
    { element: '.panel.editor' },
  );
  await next.click();
  await page.getByRole('button', { name: 'Import now' }).click();
  await page.getByText('Import done').waitFor();
  await page.getByRole('button', { name: 'Done' }).click();
  await page.locator('tbody tr').first().waitFor();
  await camera.shot(
    page,
    'operations/data-import.png',
    'Admin → System → Data import, the list of the imports made',
  );
  for (const made of await call<{ id: number }[]>(api, 'GET', '/api/data-imports')) {
    await call(api, 'POST', `/api/data-imports/${made.id}/undo`);
  }
}

async function browserSettings(camera: Camera, api: APIRequestContext, page: Page) {
  const before = await call(api, 'GET', '/api/settings/browser');
  const presets = [
    await call<{ slug: string }>(api, 'POST', '/api/presets', {
      name: 'Club room TV',
      settings: { design: builtinViewId('tv') },
    }),
    await call<{ slug: string }>(api, 'POST', '/api/presets', {
      name: 'Pit wall',
      settings: { design: builtinViewId('tower') },
    }),
  ];
  await call(api, 'PUT', '/api/settings/browser', {
    open: [{ kind: 'home' }, { kind: 'preset', slug: presets[0].slug }],
  });
  await open(page, '/browser-settings');
  await camera.shot(page, 'operations/browser-settings.png', 'Browser settings page');
  await call(api, 'PUT', '/api/settings/browser', before);
  for (const { slug } of presets) {
    const deleted = await api.delete(`/api/presets/${encodeURIComponent(slug)}`);
    if (!deleted.ok()) fail(`DELETE /api/presets/${slug}: ${deleted.status()}`);
  }
}

/** A track profile whose main device is an OSRP device on USB and
 * whose start light is a matrix of LEDs: the editor's Devices tab with the
 * main device's settings open, and its Start lights tab. Only saved, never
 * chosen, so the service connects to neither. */
async function ledLight(camera: Camera, api: APIRequestContext, page: Page) {
  const rows = 8;
  const columns = 40;
  // Five round red lamps side by side, each in a square of eight columns.
  const lamp = (i: number) => {
    const leds: number[] = [];
    for (let row = 0; row < rows; row++) {
      for (let column = 0; column < columns; column++) {
        const x = column - (8 * i + 3.5);
        const y = row - 3.5;
        if (x * x + y * y <= 13.5) leds.push(row * columns + column + 1);
      }
    }
    return leds;
  };
  const red = [0, 1, 2, 3, 4].map(lamp);
  const all = red.flat().sort((a, b) => a - b);
  const track = await call<{ id: string }>(api, 'POST', '/api/tracks', {
    ...fourLanes,
    name: 'Club track with LED light',
    devices: [
      {
        id: 'track',
        name: 'Track',
        main: true,
        // On USB: one on the network would start the search for OSRP
        // devices by mDNS, which listens beyond this computer.
        connection: { kind: 'osrp_serial', port: '/dev/ttyACM0' },
      },
      {
        id: 'lights',
        name: 'Lights',
        on_failure: 'warn',
        connection: { kind: 'adalight', port: '/dev/ttyUSB0' },
        start_lights: [
          {
            kind: 'leds',
            shape: { kind: 'matrix', rows, columns, start: 'top_left', zigzag: true },
            red,
            green: all,
            yellow: all,
            brightness: 40,
          },
        ],
      },
    ],
    lanes: fourLanes.lanes.map((lane, i) => ({
      ...lane,
      sensor: { device: 'track', input: i + 1, active: 'low' },
      power: { device: 'track', output: i + 1, on: 'high' },
    })),
  });
  await open(page, `/track-profiles/${track.id}/edit`);
  await page.getByRole('tab', { name: 'Devices' }).click();
  await page.getByRole('button', { name: 'Show the settings of Track' }).click();
  await camera.shot(
    page,
    'operations/hardware-devices.png',
    'track profile editor, Devices tab with two devices, the settings of one shown below the table',
    { width: 1440, height: 920 },
  );
  await page.getByRole('tab', { name: 'Start lights' }).click();
  await camera.shot(
    page,
    'operations/led-start-light.png',
    'track profile editor, Start lights tab with an LED matrix and the red lamps given their LEDs',
    { height: 1000 },
  );
}

/** The OSRP shots, each file's name with "osrp" in it. */
const osrpFiles = [
  'operations/osrp-devices-list.png',
  'operations/osrp-device-settings.png',
  'operations/osrp-device-firmware.png',
  'operations/osrp-track-test.png',
  'operations/osrp-connector-test.png',
];

/** Whether nothing the service or the browser sends, mDNS included, can
 * leave this computer: it has no network interface with an address but
 * loopback, as in a network namespace of its own (`unshare --net`), and,
 * on Linux, dummy interfaces, which send nowhere (`ip link add … type
 * dummy`, see `networkSettings`). */
function sealedOff(): boolean {
  const outside = Object.entries(networkInterfaces())
    .filter(([, addresses]) => addresses?.some((address) => !address.internal))
    .map(([name]) => name);
  if (outside.length === 0) return true;
  if (process.platform !== 'linux') return false;
  const links = spawnSync('ip', ['-details', '-json', 'link', 'show'], { encoding: 'utf8' });
  if (links.status !== 0) return false;
  const dummies = new Set(
    (JSON.parse(links.stdout) as { ifname: string; linkinfo?: { info_kind?: string } }[])
      .filter((link) => link.linkinfo?.info_kind === 'dummy')
      .map((link) => link.ifname),
  );
  return outside.every((name) => dummies.has(name));
}

/** The OSC firmware's simulator, `osc_sim`, listening on `port`; typing
 * into it moves its pins (`p <pin>` a car passing, `l`/`h <pin>` a pin
 * low or high). */
class OscSim {
  readonly #process: ChildProcess;
  readonly #output: string[] = [];

  constructor(binary: string, port: number) {
    this.#process = spawn(binary, [String(port)], { stdio: ['pipe', 'pipe', 'pipe'] });
    const keep = (chunk: Buffer) => {
      this.#output.push(...chunk.toString().split('\n'));
      this.#output.splice(0, Math.max(0, this.#output.length - 40));
    };
    this.#process.stdout?.on('data', keep);
    this.#process.stderr?.on('data', keep);
  }

  /** Waits until it listens. */
  async ready() {
    for (let i = 0; i < 100; i++) {
      if (this.#process.exitCode !== null) {
        fail(`osc_sim ended at once:\n${this.#output.join('\n')}`);
      }
      if (this.#output.some((line) => line.startsWith('osc_sim: OSRP on TCP port'))) return;
      await sleep(100);
    }
    fail('osc_sim did not start within 10 s.');
  }

  type(line: string) {
    this.#process.stdin?.write(`${line}\n`);
  }

  async stop() {
    if (this.#process.exitCode !== null) return;
    this.type('q');
    const ended = new Promise((done) => this.#process.once('exit', done));
    await Promise.race([ended, sleep(2000)]);
    if (this.#process.exitCode === null) this.#process.kill();
  }
}

/** An OSRP device on the network, played by the OSC firmware's simulator
 * that `SLOTPILOT_SCREENSHOT_OSC_SIM` names: the OSRP devices page with it
 * as the track profile's device, its Settings and Firmware tabs (no
 * update started), the test of the track profile and the connector test.
 *
 * Taken only where nothing can leave this computer (`sealedOff`): the
 * list of devices starts the search by mDNS, which would ask the whole
 * network. Nothing here starts a search over Bluetooth LE. The serial
 * numbers of USB ports plugged in here are swapped for invented ones. */
async function osrpShots(camera: Camera, api: APIRequestContext, page: Page) {
  if (!osrpFiles.some((file) => file.includes(filter))) return;
  const binary = process.env.SLOTPILOT_SCREENSHOT_OSC_SIM;
  if (!binary) {
    console.log('- operations/osrp-*.png: no SLOTPILOT_SCREENSHOT_OSC_SIM, not taken');
    return;
  }
  if (!existsSync(binary))
    fail(`SLOTPILOT_SCREENSHOT_OSC_SIM names ${binary}, which does not exist.`);
  if (!sealedOff()) {
    console.log(
      '- operations/osrp-*.png: this computer is on a network, which the search for OSRP\n' +
        '  devices by mDNS would reach; not taken. Run the script in a network namespace of\n' +
        '  its own (see "Screenshots" in docs/development/building.md).',
    );
    return;
  }
  // The firmware's own port, as a real device has it, unless taken.
  const port = (await portFree(7350)) ? 7350 : await freePort();
  const sim = new OscSim(binary, port);
  const swaps = camera.swaps;
  try {
    await sim.ready();
    // The device as if on the club's network, beside the service.
    camera.swaps = [
      [`127.0.0.1:${port}`, '192.168.1.50:7350'],
      ['127.0.0.1', '192.168.1.50'],
      ...swaps,
    ];
    const ports = await call<{ device: { serial_number: string | null } | null }[]>(
      api,
      'GET',
      '/api/diagnostics/ports',
    );
    for (const [i, found] of ports.entries()) {
      const serial = found.device?.serial_number;
      if (serial) camera.swaps.unshift([serial, `E66141${String(i).padStart(4, '0')}`]);
    }

    // First the connector test of a new device, while the chosen track
    // profile uses none: two pins made outputs, a few passes, an output
    // switched.
    await open(page, '/connector-test');
    await page
      .getByRole('combobox', { name: 'Connector', exact: true })
      .selectOption({ label: 'OSRP device (network)' });
    await page
      .getByRole('combobox', { name: 'Find the device', exact: true })
      .selectOption({ label: 'At a fixed address' });
    await page.getByLabel('Address', { exact: true }).fill('127.0.0.1');
    await page.getByLabel('TCP port', { exact: true }).fill(String(port));
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const pins = page.locator('table tbody tr');
    await pins.first().waitFor();
    for (const row of [4, 5]) {
      await pins.nth(row).getByRole('combobox').first().selectOption({ label: 'Output' });
    }
    await page.getByRole('button', { name: 'Apply setup' }).click();
    await page.getByRole('button', { name: 'Toggle' }).first().waitFor();
    await sleep(500);
    for (const pin of [1, 2, 1, 3, 2]) {
      sim.type(`p ${pin}`);
      await sleep(700);
    }
    await page.getByRole('button', { name: 'Toggle' }).first().click();
    await sleep(1000);
    await camera.shot(
      page,
      'operations/osrp-connector-test.png',
      'Test connector, an OSRP device connected, the pins table and the log',
      { height: 1980, retouch: true },
    );
    await page.getByRole('button', { name: 'Disconnect' }).click();
    await settle(page);

    // Then a track profile with the device on four lanes, chosen.
    const track = await call<{ id: string }>(api, 'POST', '/api/tracks', {
      ...fourLanes,
      name: 'Club track with OSC',
      devices: [
        {
          id: 'track',
          name: 'Track',
          main: true,
          connection: { kind: 'osrp_tcp', host: '127.0.0.1', port },
        },
      ],
      lanes: fourLanes.lanes.map((lane, i) => ({
        ...lane,
        sensor: { device: 'track', input: i + 1, active: 'low' },
        power: { device: 'track', output: i + 9, on: 'high' },
      })),
    });
    await command(api, { type: 'select_track', id: track.id });
    for (let i = 0; ; i++) {
      const diagnostics = await call<{ devices: { device: { state: string } }[] }>(
        api,
        'GET',
        '/api/diagnostics/track',
      );
      if (diagnostics.devices.every(({ device }) => device.state === 'connected')) break;
      if (i > 150) fail('The service did not connect to osc_sim within 15 s.');
      await sleep(100);
    }

    // A car standing on lane 2's sensor.
    sim.type('l 2');
    await open(page, '/track-test');
    await page.getByText('Connected', { exact: true }).first().waitFor();
    await sleep(1000);
    await camera.shot(
      page,
      'operations/osrp-track-test.png',
      'Test track profile, one device section open with inputs and outputs, the lanes below',
      { height: 1530, retouch: true },
    );
    sim.type('h 2');

    await open(page, '/osrp-devices');
    await page.getByRole('button', { name: 'Open' }).first().waitFor();
    await camera.shot(
      page,
      'operations/osrp-devices-list.png',
      "OSRP devices page, the list with a track profile's device",
      { retouch: true },
    );
    await page.getByRole('button', { name: 'Open' }).first().click();
    await page.getByRole('tab', { name: 'Settings' }).click();
    await settle(page);
    // Typed in, not saved.
    await page.getByRole('textbox', { name: 'Wi-Fi network' }).fill('Club Racing');
    await camera.shot(
      page,
      'operations/osrp-device-settings.png',
      'OSRP device page, Settings tab with the radio settings',
      { retouch: true },
    );
    await page.getByRole('tab', { name: 'Firmware' }).click();
    await settle(page);
    await camera.shot(
      page,
      'operations/osrp-device-firmware.png',
      'OSRP device page, Firmware tab of a device on the network',
      { retouch: true },
    );
    await open(page, '/osrp-devices');
    await command(api, { type: 'select_track', id: await clubTrack(api) });
  } finally {
    camera.swaps = swaps;
    await sim.stop();
  }
}

/** The network settings with the address for displays left to the
 * service, which shows the address it works out (Automatic, "Worked out
 * right now: …"). The tour's service listens on `127.0.0.1` only and has a
 * fixed address, so it has none to show; a second service with a fresh
 * data folder listens on every address of the computer instead, on port
 * 8080 where free, and works out the address of its one network.
 *
 * Taken only where nothing can leave this computer (`sealedOff`) and that
 * network is a dummy interface with the invented address of the club's
 * network that the other pictures show (`displayAddress`), so the page
 * shows nothing of this computer: in a network namespace of its own (see
 * "Screenshots" in `docs/development/building.md`). */
async function networkSettings(browser: Browser, binary: string, camera: Camera) {
  const file = 'operations/network-settings.png';
  if (!file.includes(filter)) return;
  const invented = new URL(displayAddress).hostname;
  const skip = (why: string) =>
    console.log(
      `- ${file}: ${why}; not taken. Run the script in a network namespace of its own\n` +
        `  with a dummy interface at ${invented} (see "Screenshots" in docs/development/building.md).`,
    );
  if (!sealedOff()) return skip('this computer is on a network');
  const addresses = Object.values(networkInterfaces()).flat();
  const outside = addresses.filter((address) => address !== undefined && !address.internal);
  if (!outside.some((address) => address?.address === invented)) {
    return skip(`no network interface at ${invented}`);
  }
  const port = (await portFree(8080)) ? 8080 : await freePort();
  const base = `http://127.0.0.1:${port}`;
  const dataDir = newDataDir();
  const server = startServer(binary, port, dataDir, '0.0.0.0');
  const swaps = camera.swaps;
  try {
    await waitForServer(base, server);
    const { context, api, page } = await openContext(browser, base);
    await setUpAdministrator(api, adminName, password);
    const settings = await call<{ fixed: string | null; automatic: { address: string | null } }>(
      api,
      'GET',
      '/api/settings/display-address',
    );
    const workedOut = `http://${invented}:${port}`;
    if (settings.fixed !== null || settings.automatic.address !== workedOut) {
      await context.close();
      return skip(`the service works out ${settings.automatic.address}, not ${workedOut}`);
    }
    // The port of a real installation, if 8080 was taken here.
    camera.swaps = [[workedOut, displayAddress]];
    await open(page, '/network-settings');
    await page.getByText('Worked out right now:').waitFor();
    await camera.shot(
      page,
      file,
      'Admin → Settings → Network, Automatic chosen with the line "Worked out right now: …"',
      { retouch: true },
    );
    await context.close();
  } finally {
    camera.swaps = swaps;
    await stopServer(server);
    removeDataDir(dataDir);
  }
}

/** What the logo of an invented club's track shows. */
const clubLogo = (color: string, name: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 340 100"><rect width="340" height="100" rx="18" fill="${color}"/><text x="170" y="66" font-size="44" font-family="sans-serif" font-weight="700" text-anchor="middle" fill="#fff">${name}</text></svg>`;

/** A club of the pictures of the series package: a service of its own. */
interface Club {
  api: APIRequestContext;
  page: Page;
  watch: RaceWatch;
}

/** Drives race day `number` of the series at `club` with those of
 * its drivers who have the last names `present`, the first the fastest. */
async function driveDay({ api, watch }: Club, number: number, present: string[]) {
  const people = await call<{ id: number; last_name: string }[]>(api, 'GET', '/api/drivers');
  const cars = await call<{ id: number }[]>(api, 'GET', '/api/cars');
  const ids = present.map((last) => {
    const found = people.find((driver) => driver.last_name === last);
    return found?.id ?? fail(`The driver ${last} is missing.`);
  });
  const days = await call<{ id: number; day: { round: { number: number } | null } }[]>(
    api,
    'GET',
    '/api/evenings',
  );
  const day = days.find((each) => each.day.round?.number === number);
  if (day === undefined) fail(`Race day ${number} is missing.`);
  await call(api, 'POST', `/api/evenings/${day.id}/begin`, {
    entrants: ids.map((driver, i) => ({ driver, car: cars[i].id })),
  });
  await sleep(500);
  await command(api, { type: 'start' });
  await driveSeated(api, watch, ids, 5);
  await backToSetup(api, watch);
  await sleep(500);
}

/** A series that two clubs drive on their own tracks, each with a service
 * and data folder of its own. The first drives a race day; the second
 * imports the series package (the picture of the matching), drives the
 * next one and hands the series back, with a driver changed at both (the
 * preview with a conflict). Then the page of the series at the first. */
async function seriesPackage(browser: Browser, binary: string, camera: Camera) {
  const file = (name: string) => `race-control/series-package-${name}.png`;
  if (!['export', 'matching', 'preview'].some((name) => file(name).includes(filter))) return;
  const servers: ChildProcess[] = [];
  const folders: string[] = [];
  const watches: RaceWatch[] = [];
  const contexts: { close(): Promise<void> }[] = [];

  const openClub = async (track: string, logo: [color: string, name: string]): Promise<Club> => {
    const port = await freePort();
    const base = `http://127.0.0.1:${port}`;
    const dataDir = newDataDir();
    folders.push(dataDir);
    const server = startServer(binary, port, dataDir);
    servers.push(server);
    await waitForServer(base, server);
    const { context, api, page } = await openContext(browser, base);
    contexts.push(context);
    await setUpAdministrator(api, adminName, password);
    const { id } = await call<{ id: string }>(api, 'POST', '/api/tracks', {
      ...fourLanes,
      name: track,
    });
    const answer = await api.put(`/api/tracks/${encodeURIComponent(id)}/logo`, {
      data: Buffer.from(clubLogo(...logo)),
      headers: { 'content-type': 'image/svg+xml' },
    });
    if (!answer.ok()) fail(`The logo of ${track}: ${answer.status()}`);
    await command(api, { type: 'select_track', id });
    const watch = new RaceWatch(base);
    watches.push(watch);
    return { api, page, watch };
  };
  const packed = async ({ api }: Club) => {
    const [series] = await call<{ id: number }[]>(api, 'GET', '/api/series');
    const answer = await api.post(`/api/series/${series.id}/package`);
    if (!answer.ok()) fail(`The series package: ${answer.status()} ${await answer.text()}`);
    return answer.body();
  };
  const choosePackage = async ({ page }: Club, buffer: Buffer) => {
    await open(page, '/race-days/series/new/import');
    await page
      .locator('input[type=file]')
      .setInputFiles({ name: 'series-package.zip', mimeType: 'application/zip', buffer });
  };
  const importNow = async ({ page }: Club) => {
    await page.getByRole('button', { name: 'Import now' }).click();
    await page.getByText('Series package imported').waitFor();
  };
  const shorten = async ({ api }: Club, last: string, short_name: string) => {
    const people = await call<{ id: number; first_name: string; last_name: string }[]>(
      api,
      'GET',
      '/api/drivers',
    );
    const driver = people.find(({ last_name }) => last_name === last);
    if (driver === undefined) fail(`The driver ${last} is missing.`);
    const { id, first_name, last_name } = driver;
    await call(api, 'PUT', `/api/drivers/${id}`, { first_name, last_name, short_name });
  };

  try {
    const home = await openClub(fourLanes.name, ['#1d4ed8', 'CLUB']);
    const entrants: { driver: number; car: number | null }[] = [];
    for (const [i, driver] of drivers.entries()) {
      const { id } = await call<{ id: number }>(home.api, 'POST', '/api/drivers', driver);
      const car = cars[i]
        ? await call<{ id: number }>(home.api, 'POST', '/api/cars', cars[i])
        : null;
      entrants.push({ driver: id, car: car?.id ?? null });
    }
    const race = await newRaceProfile(home.api, {
      name: 'Series race',
      mode: { kind: 'laps', laps: 5 },
    });
    const made = await call<{ id: number }>(home.api, 'POST', '/api/series', {
      name: 'Two Clubs Cup',
      kind: 'drivers',
      scheme: clubScheme,
      tie_break: 'places',
    });
    await call(home.api, 'PUT', `/api/series/${made.id}/entrants`, { entrants });
    await call(home.api, 'PUT', `/api/series/${made.id}/plan`, {
      plan: [{ kind: 'race', race_profile: race }],
    });
    const track = await clubTrack(home.api);
    await call(home.api, 'POST', '/api/evenings/plan', {
      series: made.id,
      evenings: [track, null, track, null].map((track, i) => ({
        name: '',
        date: new Date(Date.now() + (i - 1) * 14 * 86_400_000).toISOString().slice(0, 10),
        track,
      })),
    });
    await driveDay(home, 1, ['Lindqvist', 'Brandt', 'Ricci', 'Okafor']);

    const guest = await openClub('Cellar Speedway', ['#b91c1c', 'CELLAR']);
    for (const driver of [
      drivers[0],
      drivers[1],
      // Spelled in another way, and two of one name.
      { first_name: 'Elena', last_name: 'Rizzi', short_name: 'ERZ' },
      { first_name: 'Tom', last_name: 'Okafor', short_name: 'TOK', birth_date: '1971-04-09' },
      { first_name: 'Tom', last_name: 'Okafor', short_name: 'TO2', birth_date: '2004-08-21' },
      { first_name: 'Greta', last_name: 'Holm', short_name: 'GHO' },
    ]) {
      await call(guest.api, 'POST', '/api/drivers', driver);
    }
    await call(guest.api, 'POST', '/api/cars', cars[0]);
    await choosePackage(guest, await packed(home));
    const who = (name: string) =>
      guest.page.locator('.rows li', { hasText: name }).getByRole('combobox');
    await who('Tom Okafor').waitFor();
    await camera.shot(
      guest.page,
      file('matching'),
      'matching step of the import of a series package',
      { height: 940 },
    );
    for (const [name, here] of [
      ['Tom Okafor', '1971'],
      ['Elena Ricci', 'Elena Rizzi'],
    ]) {
      await who(name).click();
      await who(name).press('ArrowDown');
      await guest.page.locator('[role=option]', { hasText: here }).first().click();
    }
    await guest.page.getByRole('button', { name: 'Next', exact: true }).click();
    await importNow(guest);
    await driveDay(guest, 2, ['Hartley', 'Rizzi', 'Novak', 'Lindqvist']);

    await shorten(home, 'Brandt', 'BRA');
    // The times of changes are in seconds; the one in the package is newer.
    await sleep(1100);
    await shorten(guest, 'Brandt', 'JON');
    await choosePackage(home, await packed(guest));
    await home.page.getByText('Different here and in the package').waitFor();
    await camera.shot(
      home.page,
      file('preview'),
      'preview of the import of a series package, with a conflict',
      { height: 900 },
    );
    await importNow(home);
    await open(home.page, `/race-days/series/${made.id}/view`);
    await camera.shot(
      home.page,
      file('export'),
      'page of a series at two tracks, with the button to export its package',
      { height: 1070 },
    );
  } finally {
    for (const watch of watches) watch.close();
    for (const context of contexts) await context.close();
    for (const server of servers) await stopServer(server);
    for (const folder of folders) removeDataDir(folder);
  }
}

/** A poster for the slide show: a title and a line on a gradient. */
const poster = (from: string, to: string, title: string, line: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs>
<rect width="1600" height="900" fill="url(#g)"/>
<g fill="none" stroke="#fff" stroke-opacity="0.18" stroke-width="28"><path d="M-50 700 C 400 520, 700 880, 1100 620 S 1550 420, 1700 520"/><path d="M-50 780 C 400 600, 700 960, 1100 700 S 1550 500, 1700 600"/></g>
<text x="800" y="380" text-anchor="middle" font-family="sans-serif" font-weight="700" font-size="120" fill="#fff">${title}</text>
<text x="800" y="490" text-anchor="middle" font-family="sans-serif" font-size="56" fill="#fff" fill-opacity="0.85">${line}</text>
</svg>`;

/** The Extensions page as a club might see it after a while: a copy of a
 * built-in theme chosen for the display, a theme copied in by hand with a
 * problem, and a folder without a manifest, which the page lists under its
 * other packages. All are gone afterwards and both areas show the standard
 * look again. */
async function extensionsPage(camera: Camera, api: APIRequestContext, page: Page, dataDir: string) {
  const theme = await call<{ id: string }>(api, 'POST', '/api/themes', {
    name: 'Club colours',
    copy_of: 'slotpilot-neon',
  });
  await call(api, 'PUT', '/api/settings/appearance', { display: theme.id, interface: null });
  const byHand = {
    'old-stuff/notes.txt': 'notes\n',
    'club-broken/extension.json': JSON.stringify({
      format: 'slotpilot.extension',
      api: 1,
      id: 'club-broken',
      name: 'Club (broken)',
      version: '1.0.0',
      themes: [{ id: 'theme', name: 'Club (broken)', dark: { accent: 'red' } }],
    }),
  };
  const folder = join(dataDir, 'extensions');
  for (const [path, text] of Object.entries(byHand)) {
    mkdirSync(dirname(join(folder, path)), { recursive: true });
    writeFileSync(join(folder, path), text);
  }
  await open(page, '/extensions/themes');
  // Wide enough for the head in one line and the preview beside the list,
  // and tall enough for both.
  const wide = { width: 1600, height: viewport.height };
  await page.setViewportSize(wide);
  // The preview of the theme copied: a click on its row.
  await page.locator('tr', { hasText: 'Club colours' }).locator('td').first().click();
  await page.frameLocator('iframe').first().locator('body').waitFor();
  await sleep(2000);
  await page.evaluate('window.scrollTo(0, 0)');
  const list = await page.locator('table').last().boundingBox();
  const preview = await page.locator('.theme-preview').boundingBox();
  if (list === null || preview === null) fail('No list of themes on the Extensions page.');
  const bottom = Math.max(list.y + list.height, preview.y + preview.height);
  const height = Math.ceil(bottom + 32);
  await page.setViewportSize(viewport);
  await camera.shot(
    page,
    'operations/extensions.png',
    'Admin → Extensions, the Themes tab with the theme per area, the list of themes in groups and the preview of one',
    { ...wide, height },
  );
  await themeEditor(camera, api, page, theme.id);
  for (const id of [packageOf(theme.id), 'old-stuff', 'club-broken']) {
    const deleted = await api.delete(`/api/extensions/${id}`);
    if (!deleted.ok()) fail(`DELETE /api/extensions/${id}: ${deleted.status()}`);
  }
  await call(api, 'PUT', '/api/settings/appearance', { display: null, interface: null });
}

/** A frame around a page across, as an SVG: the background of the sample
 * certificate design. */
const certificateFrame =
  '<svg xmlns="http://www.w3.org/2000/svg" width="297" height="210" viewBox="0 0 297 210">' +
  '<rect width="297" height="210" fill="#fffdf5"/>' +
  '<rect x="6" y="6" width="285" height="198" fill="none" stroke="#7c2d12" stroke-width="3"/>' +
  '<rect x="11" y="11" width="275" height="188" fill="none" stroke="#b45309" stroke-width="0.8"/>' +
  '<path d="M6 40 L40 6 M257 6 L291 40 M291 170 L257 204 M40 204 L6 170" stroke="#b45309" stroke-width="1.5"/>' +
  '<circle cx="148.5" cy="69" r="17" fill="#fef3c7" stroke="#b45309" stroke-width="1"/></svg>';

/** A small badge of a sponsor, as an SVG: the image field of the sample
 * certificate design. */
const certificateBadge =
  '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="80" viewBox="0 0 200 80">' +
  '<rect width="200" height="80" rx="12" fill="#1f2937"/>' +
  '<text x="100" y="52" text-anchor="middle" font-family="sans-serif" font-size="30" ' +
  'font-weight="700" fill="#fbbf24">Sponsor</text></svg>';

/** Makes the sample certificate design over the API, as the editor saves
 * one: made, then its files, then the design: a page across in a frame
 * with a field of every kind. Gives its id. */
async function sampleCertificateDesign(api: APIRequestContext): Promise<string> {
  const name = 'Club frame';
  const { id } = await call<{ id: string }>(api, 'POST', '/api/certificate-designs', { name });
  for (const [path, svg] of [
    ['images/frame.svg', certificateFrame],
    ['images/sponsor.svg', certificateBadge],
  ]) {
    const response = await api.put(`/api/certificate-designs/${id}/files/${path}`, {
      data: Buffer.from(svg),
      headers: { 'content-type': 'image/svg+xml' },
    });
    if (!response.ok()) {
      fail(`PUT /api/certificate-designs/${id}/files/${path}: ${response.status()}`);
    }
  }
  const serif = { family: 'Noto Serif Display', weight: 700 };
  const ink = '#1f2937';
  await call(api, 'PUT', `/api/certificate-designs/${id}`, {
    name,
    design: {
      page: 'landscape',
      paper: '#fffdf5',
      background: { file: 'images/frame.svg' },
      fonts: [],
      fields: [
        {
          kind: 'text',
          text: 'Certificate',
          x: 20,
          y: 17,
          width: 257,
          height: 20,
          font: serif,
          size: 40,
          color: '#7c2d12',
        },
        { kind: 'run', x: 20, y: 40, width: 257, height: 7, size: 12, color: '#4b5563' },
        { kind: 'driver_photo', x: 26, y: 52, width: 34, height: 34, fit: 'cover' },
        // In the circle of the frame, which is 34 mm across at 69 mm.
        { kind: 'place', x: 123.5, y: 55, width: 50, height: 28, font: serif, size: 48 },
        { kind: 'car_image', x: 237, y: 52, width: 34, height: 34 },
        { kind: 'name', x: 30, y: 90, width: 237, height: 15, font: serif, size: 30 },
        { kind: 'drivers', x: 30, y: 106, width: 237, height: 6, size: 11 },
        { kind: 'car', x: 30, y: 113, width: 237, height: 7, size: 12, color: '#4b5563' },
        {
          kind: 'values',
          x: 50,
          y: 124,
          width: 197,
          height: 17,
          size: 16,
          layout: 'row',
          label_size: 8,
          label_color: '#6b7280',
        },
        { kind: 'event', x: 20, y: 146, width: 257, height: 10, font: serif, size: 16 },
        { kind: 'location', x: 30, y: 160, width: 110, height: 7, size: 11, align: 'left' },
        { kind: 'date', x: 157, y: 160, width: 110, height: 7, size: 11, align: 'right' },
        // Clear of the frame's corners.
        { kind: 'logo', x: 30, y: 170, width: 52, height: 20 },
        { kind: 'image', file: 'images/sponsor.svg', x: 123.5, y: 171, width: 50, height: 20 },
        { kind: 'signature', x: 187, y: 172, width: 76, height: 16, size: 10, line_color: ink },
      ],
    },
  });
  return id;
}

/** The certificates tab of the Extensions page: the sample design chosen
 * for certificates, beside a design with a problem, with the preview of the sample design; then
 * the editor on the sample design and the certificates of a race in it.
 * With the logo for printouts, which the design's logo field shows. */
async function certificateDesigns(
  camera: Camera,
  api: APIRequestContext,
  page: Page,
  dataDir: string,
) {
  const before = await call<{ design: string }>(api, 'GET', '/api/settings/certificates');
  await setPrintLogo(api, true);
  const id = await sampleCertificateDesign(api);
  await call(api, 'PUT', '/api/settings/certificates', { design: id });
  const byHand = {
    'winter-cup/extension.json': JSON.stringify({
      format: 'slotpilot.extension',
      api: 1,
      id: 'winter-cup',
      name: 'Winter cup',
      version: '0.9.0',
      certificates: [
        {
          id: 'certificate',
          name: 'Winter cup',
          page: 'portrait',
          background: { file: 'images/snow.png' },
          fields: [],
        },
      ],
    }),
  };
  const folder = join(dataDir, 'extensions');
  for (const [path, text] of Object.entries(byHand)) {
    mkdirSync(dirname(join(folder, path)), { recursive: true });
    writeFileSync(join(folder, path), text);
  }
  await open(page, '/extensions/certificates');
  await page.locator('.certificate-preview .sheet').waitFor();
  await page.locator('.builtin-designs .sheet').last().waitFor();
  await sleep(1500);
  // Down to the designs to copy below the preview.
  await page.setViewportSize({ width: 1600, height: 1040 });
  await page.evaluate('window.scrollTo(0, 0)');
  const toCopy = await page.locator('.builtin-designs').boundingBox();
  if (toCopy === null) fail('No designs to copy on the Certificates tab.');
  await page.setViewportSize(viewport);
  await camera.shot(
    page,
    'operations/extensions-certificates.png',
    'Admin → Extensions, the Certificates tab with the list of designs and the preview of one',
    { width: 1600, height: Math.max(1040, Math.ceil(toCopy.y + toCopy.height + 32)) },
  );
  // The editor on the sample design, its name field selected.
  await open(page, `/extensions/certificates/${id}/edit`);
  await page.locator('.certificate-canvas .frame').first().waitFor();
  await page.locator('.field-list .field-pick', { hasText: 'Name' }).click();
  await sleep(1500);
  await camera.shot(
    page,
    'operations/certificate-editor.png',
    'Admin → Extensions → a certificate design edited, the page beside the field list and the form of the field selected',
    { width: 1600, height: 1040 },
  );
  // The certificates of a race in the sample design, which is across.
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const race = results.find((result) => result.kind === 'race');
  if (race === undefined) fail('No race was saved.');
  await open(page, `/results/${race.id}/certificates`);
  await page.locator('.sheet').first().waitFor();
  await sleep(1500);
  await camera.shot(
    page,
    'race-control/certificates-own.png',
    'the certificates of a race in a design of the club’s own, across, chosen beside the built-in ones',
  );
  for (const each of [packageOf(id), 'winter-cup']) {
    const deleted = await api.delete(`/api/extensions/${each}`);
    if (!deleted.ok()) fail(`DELETE /api/extensions/${each}: ${deleted.status()}`);
  }
  await call(api, 'PUT', '/api/settings/certificates', before);
  await setPrintLogo(api, false);
}

/** Makes the layout `layout` named `name` over the API, as the editor
 * saves one: made, then its images, then the layout. Gives its id. */
async function makeLayout(
  api: APIRequestContext,
  name: string,
  layout: LayoutFile,
  images: Record<string, string> = {},
): Promise<string> {
  const { id } = await call<{ id: string }>(api, 'POST', '/api/layouts', { name });
  for (const [path, svg] of Object.entries(images)) {
    const response = await api.put(`/api/layouts/${id}/files/${path}`, {
      data: Buffer.from(svg),
      headers: { 'content-type': 'image/svg+xml' },
    });
    if (!response.ok()) fail(`PUT /api/layouts/${id}/files/${path}: ${response.status()}`);
  }
  await call(api, 'PUT', `/api/layouts/${id}`, { name, layout });
  return id;
}

/** The layouts tab of the Extensions page as a club might see it: the
 * club's example with its preview open, a layout with a block of a plugin
 * that is not installed, one on the starter layout switched off, and one
 * copied in by hand without its layout, with a problem; then the editor on
 * the example, its text selected, and the introduction's card of it. All
 * are gone afterwards. */
async function layoutPages(camera: Camera, api: APIRequestContext, page: Page, dataDir: string) {
  const example = await makeLayout(api, 'Club night', exampleLayout, exampleImages);
  const weather = await makeLayout(api, 'Weather wall', missingBlockLayout);
  const off = await call<{ id: string }>(api, 'POST', '/api/layouts', { name: 'Pit wall' });
  const [offPackage, offPart] = off.id.split('/');
  await call(api, 'PUT', `/api/extensions/${offPackage}/parts/${offPart}/enabled`, {
    enabled: false,
  });
  const broken = 'big-screen-layout';
  const manifest = join(dataDir, 'extensions', broken, 'extension.json');
  mkdirSync(dirname(manifest), { recursive: true });
  writeFileSync(
    manifest,
    JSON.stringify({
      format: 'slotpilot.extension',
      api: 1,
      id: broken,
      name: 'Big screen layout',
      version: '0.3.0',
      layouts: [{ id: 'layout', name: 'Big screen layout' }],
    }),
  );
  const wide = { width: 1600, height: viewport.height };
  await page.setViewportSize(wide);
  await open(page, '/extensions/layouts');
  await page
    .getByRole('row', { name: /Club night/ })
    .getByRole('button', { name: 'Preview' })
    .click();
  await page.frameLocator('.layout-preview iframe').locator('body').waitFor();
  await sleep(2500);
  // Down to the views to copy below the preview.
  const templates = await page.locator('.templates').boundingBox();
  if (templates === null) fail('No views to copy on the Layouts tab.');
  const height = Math.ceil(templates.y + templates.height + 32);
  await page.setViewportSize(viewport);
  await camera.shot(
    page,
    'operations/extensions-layouts.png',
    'Admin → Extensions, the Layouts tab with the list of layouts and the preview of one',
    { ...wide, height },
  );

  // The question where a new layout goes, asked before it is made;
  // cancelled, so nothing is made.
  await page.evaluate('window.scrollTo(0, 0)');
  await page.getByRole('button', { name: 'New layout' }).click();
  const question = page.getByRole('dialog');
  await question.getByRole('button', { name: 'Continue' }).waitFor();
  await sleep(500);
  await camera.shot(
    page,
    'operations/package-dialog.png',
    'Admin → Extensions, the question which package a new layout goes into',
    { element: 'dialog[open]' },
  );
  await question.getByRole('button', { name: 'Cancel' }).click();
  await question.waitFor({ state: 'detached' });

  // Tall enough for the palette and the list of blocks.
  const editor = { width: 1600, height: 1250 };
  await page.setViewportSize(editor);
  await open(page, `/extensions/layouts/${example}/edit`);
  await page.frameLocator('iframe').locator('body').waitFor();
  await page.locator('.block-list .block-pick', { hasText: 'Text' }).first().click();
  // The click scrolls the list into view; the picture starts at the top.
  await page.evaluate('window.scrollTo(0, 0)');
  await sleep(2500);
  await page.setViewportSize(viewport);
  await camera.shot(
    page,
    'operations/layout-editor.png',
    'Admin → Extensions → a layout edited, the preview with the block selected beside the palette and the list of blocks',
    editor,
  );
  await camera.intro(page, 'layouts', {
    window: { width: 1600, height: 1000 },
    around: ['.layout-stage'],
    pad: 8,
  });
  for (const id of [example, weather, off.id, broken].map(packageOf)) {
    const deleted = await api.delete(`/api/extensions/${id}`);
    if (!deleted.ok()) fail(`DELETE /api/extensions/${id}: ${deleted.status()}`);
  }
}

/** The example plugin of the repository, `examples/plugins/board-view`:
 * a lap board as a race view, and a block with the latest race event. */
const examplePlugin = 'board-view';
/** Its plugin's id, `<package>/<plugin>`, which is the id of its view. */
const examplePluginId = `${examplePlugin}/board`;
const examplePluginDir = join(repoDir, 'examples', 'plugins', examplePlugin);
/** The club's name the example shows, its plugin's setting. */
const exampleClub = 'Northside Slot Club';

/** Copies the example plugin into the data folder by hand, approves its
 * plugins and gives it the club's name. */
async function installExamplePlugin(api: APIRequestContext, dataDir: string) {
  cpSync(examplePluginDir, join(dataDir, 'extensions', examplePlugin), { recursive: true });
  await call(api, 'PUT', `/api/extensions/${examplePlugin}/approval`, { approved: true });
  await call(api, 'PUT', `/api/plugins/${examplePluginId}/settings`, { club: exampleClub });
}

/** The package `id` as a ZIP file, as one uploads it: its files (by path,
 * or the folder `from`) copied into the data folder by hand, exported over
 * the API and deleted again. */
async function packageZip(
  api: APIRequestContext,
  dataDir: string,
  id: string,
  from: string | Record<string, string>,
): Promise<Buffer> {
  const folder = join(dataDir, 'extensions', id);
  if (typeof from === 'string') {
    cpSync(from, folder, { recursive: true });
  } else {
    for (const [path, text] of Object.entries(from)) {
      mkdirSync(dirname(join(folder, path)), { recursive: true });
      writeFileSync(join(folder, path), text);
    }
  }
  const exported = await api.get(`/api/extensions/${id}/export.zip`);
  if (!exported.ok()) fail(`GET /api/extensions/${id}/export.zip: ${exported.status()}`);
  const zip = await exported.body();
  const deleted = await api.delete(`/api/extensions/${id}`);
  if (!deleted.ok()) fail(`DELETE /api/extensions/${id}: ${deleted.status()}`);
  return zip;
}

/** A plugin of a club with a mistake: its view looks for a lane the track
 * does not have and fails when it is shown, which its log tells. */
const buggyPlugin = 'pit-timer';
/** Its plugin's id, the id of its view too. */
const buggyPluginId = `${buggyPlugin}/timer`;
const buggyPluginFiles = {
  'extension.json': JSON.stringify({
    format: 'slotpilot.extension',
    api: 1,
    id: buggyPlugin,
    name: 'Pit timer',
    version: '0.2.0',
    plugins: [
      {
        id: 'timer',
        name: 'Pit timer',
        views: [{ title: 'Pit timer', module: 'web/timer.js', lanes: true }],
      },
    ],
  }),
  'web/timer.js': `// The pit timer: the laps of lane 8, large.
export function mount(target, view) {
  const root = target.ownerDocument.createElement('div');
  target.append(root);
  const draw = () => {
    const lane = view.snapshot.standings.find((standing) => standing.lane === 7);
    root.textContent = String(lane.laps);
  };
  draw();
  const stop = view.subscribe(draw);
  return {
    unmount() {
      stop();
      root.remove();
    },
  };
}
`,
};

/** A plugin copied in by hand that brings neither a view nor a block,
 * which the Plugins tab lists with its problem. */
const brokenPlugin = 'lap-board';
const brokenPluginManifest = JSON.stringify({
  format: 'slotpilot.extension',
  api: 1,
  id: brokenPlugin,
  name: 'Lap board',
  version: '0.3.0',
  plugins: [{ id: 'board', name: 'Lap board' }],
});

/** The plugins tab of the Extensions page as a club might see it: the
 * example plugin uploaded on the tab, with the question before it is
 * switched on and then its settings; a plugin with a mistake, whose view
 * failed on a page of an administrator, with its log; and a plugin copied
 * in by hand with a problem. All are gone afterwards. */
async function pluginPages(camera: Camera, api: APIRequestContext, page: Page, dataDir: string) {
  // The plugin with a mistake, uploaded and switched on over the API, and
  // its view opened here, where an administrator is logged in, so that
  // the error goes into its log.
  const buggy = await packageZip(api, dataDir, buggyPlugin, buggyPluginFiles);
  const uploaded = await api.post('/api/extensions', {
    data: buggy,
    headers: { 'content-type': 'application/zip' },
  });
  if (!uploaded.ok()) fail(`POST /api/extensions: ${uploaded.status()}`);
  await call(api, 'PUT', `/api/extensions/${buggyPlugin}/approval`, { approved: true });
  await open(page, packageViewPath(buggyPluginId));
  const end = Date.now() + 15_000;
  for (;;) {
    const log = await call<{ entries: { level: string }[] }>(
      api,
      'GET',
      `/api/plugins/${buggyPluginId}/log`,
    );
    if (log.entries.some((entry) => entry.level === 'error')) break;
    if (Date.now() > end) fail(`No error in the log of ${buggyPluginId}.`);
    await sleep(250);
  }
  const manifest = join(dataDir, 'extensions', brokenPlugin, 'extension.json');
  mkdirSync(dirname(manifest), { recursive: true });
  writeFileSync(manifest, brokenPluginManifest);

  // The example, uploaded on the Installed tab, which then asks to approve
  // the plugins of its package.
  const example = await packageZip(api, dataDir, examplePlugin, examplePluginDir);
  const wide = { width: 1600, height: viewport.height };
  await page.setViewportSize(wide);
  await open(page, '/extensions/installed');
  await page
    .locator('input[type=file]')
    .first()
    .setInputFiles({
      name: `${examplePlugin}.zip`,
      mimeType: 'application/zip',
      buffer: example,
    });
  const question = page.getByRole('dialog');
  await question.getByRole('button', { name: 'Approve' }).waitFor();
  await sleep(500);
  await camera.shot(
    page,
    'operations/plugin-switch-on.png',
    "Admin → Extensions, the Installed tab, the question before a package's plugins are approved",
  );
  await question.getByRole('button', { name: 'Approve' }).click();
  await question.waitFor({ state: 'detached' });
  await settle(page);
  await installedTab(camera, api, page);
  await open(page, '/extensions/plugins');

  // Its settings, the club's name filled in and saved.
  const row = (name: string) => page.getByRole('row', { name: new RegExp(name) });
  await row('Board view').getByRole('button', { name: 'Settings' }).click();
  await page.getByLabel('Club name').fill(exampleClub);
  await page.getByRole('button', { name: 'Save' }).click();
  await settle(page);
  await sleep(1000);
  // Down to the panel below the list, from the top of the page.
  const downToPanel = async () => {
    await page.setViewportSize({ ...wide, height: 1600 });
    await page.evaluate('window.scrollTo(0, 0)');
    const panel = await page.locator('.plugin-panel').boundingBox();
    if (panel === null) fail('No panel below the list of plugins.');
    await page.setViewportSize(viewport);
    return { ...wide, height: Math.max(viewport.height, Math.ceil(panel.y + panel.height + 32)) };
  };
  await camera.shot(
    page,
    'operations/plugins.png',
    'Admin → Extensions, the Plugins tab with the list of plugins and the settings of one',
    await downToPanel(),
  );

  // The log of the plugin with the mistake.
  await page.setViewportSize(wide);
  await row('Pit timer').getByRole('button', { name: 'Log' }).click();
  await page.locator('.log-line.level-error').first().waitFor();
  await sleep(500);
  await camera.shot(
    page,
    'operations/plugin-log.png',
    'Admin → Extensions, the Plugins tab with the log of a plugin whose view failed',
    await downToPanel(),
  );

  for (const id of [examplePlugin, buggyPlugin, brokenPlugin]) {
    const deleted = await api.delete(`/api/extensions/${id}`);
    if (!deleted.ok()) fail(`DELETE /api/extensions/${id}: ${deleted.status()}`);
  }
}

/** The Installed tab with the packages of `pluginPages` and a package made
 * here with a theme and a layout, the example's details open below the
 * list. The package made here is gone afterwards. */
async function installedTab(camera: Camera, api: APIRequestContext, page: Page) {
  const theme = await call<{ id: string }>(api, 'POST', '/api/themes', {
    name: 'Club colours',
    copy_of: 'slotpilot-neon',
    package: { name: 'Club' },
  });
  const club = packageOf(theme.id);
  await call(api, 'POST', '/api/layouts', { name: 'Pit wall', package: { id: club } });
  const wide = { width: 1600, height: viewport.height };
  await page.setViewportSize(wide);
  await open(page, '/extensions/installed');
  await page
    .getByRole('row', { name: /Board view/ })
    .locator('td')
    .first()
    .click();
  await page.locator('.package-panel').waitFor();
  await sleep(500);
  await page.evaluate('window.scrollTo(0, 0)');
  // Down to the end of the details below the list.
  await page.setViewportSize({ ...wide, height: 1600 });
  const panel = await page.locator('.package-panel').boundingBox();
  if (panel === null) fail('No details below the list of packages.');
  await page.setViewportSize(wide);
  await camera.shot(
    page,
    'operations/extensions-installed.png',
    'Admin → Extensions, the Installed tab with the list of packages and the details of an uploaded one',
    { ...wide, height: Math.max(viewport.height, Math.ceil(panel.y + panel.height + 32)) },
  );
  const deleted = await api.delete(`/api/extensions/${club}`);
  if (!deleted.ok()) fail(`DELETE /api/extensions/${club}: ${deleted.status()}`);
}

/** The theme editor on the copy `id` of a built-in theme, with a logo of
 * its own, which the preview beside the form shows on a race view. */
async function themeEditor(camera: Camera, api: APIRequestContext, page: Page, id: string) {
  const logo =
    '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="80" viewBox="0 0 320 80">' +
    '<rect width="320" height="80" rx="14" fill="#7c2d12"/><circle cx="40" cy="40" r="24" fill="#fbbf24"/>' +
    '<text x="76" y="52" font-family="sans-serif" font-size="34" font-weight="700" fill="#fff7ed">' +
    'Club Racing</text></svg>';
  const response = await api.put(`/api/themes/${id}/files/logo-light`, {
    data: Buffer.from(logo),
    headers: { 'content-type': 'image/svg+xml' },
  });
  if (!response.ok()) fail(`PUT /api/themes/${id}/files/logo-light: ${response.status()}`);
  await open(page, `/extensions/themes/${id}/edit`);
  await page.getByRole('tab', { name: 'Light' }).waitFor();
  // The preview shows once its page has taken the theme.
  await page.frameLocator('iframe').locator('body').waitFor();
  await sleep(2000);
  await camera.shot(
    page,
    'operations/theme-editor.png',
    'Admin → Extensions → a theme of one’s own edited, the colours in light beside the preview',
    { width: 1600, height: 1000 },
  );
}

/** The result settings with a logo for printouts, set over the API first
 * and deleted again after, so the printouts of other shots stay as they
 * were. */
async function resultSettings(camera: Camera, api: APIRequestContext, page: Page) {
  await setPrintLogo(api, true);
  await open(page, '/result-settings');
  await page.getByRole('button', { name: 'Remove logo' }).waitFor();
  await camera.shot(
    page,
    'race-control/result-settings.png',
    'Admin → Settings → Results, the outlier threshold and the logo for printouts',
  );
  await setPrintLogo(api, false);
}

/** A club's logo for printouts (Settings → Results). */
const printLogo =
  '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="80" viewBox="0 0 320 80">' +
  '<rect width="320" height="80" rx="14" fill="#7c2d12"/><circle cx="40" cy="40" r="24" fill="#fbbf24"/>' +
  '<text x="76" y="52" font-family="sans-serif" font-size="34" font-weight="700" fill="#fff7ed">' +
  'Club Racing</text></svg>';

/** Sets the logo for printouts (`on`) or removes it again. */
async function setPrintLogo(api: APIRequestContext, on: boolean) {
  const response = on
    ? await api.put('/api/print-logo', {
        data: Buffer.from(printLogo),
        headers: { 'content-type': 'image/svg+xml' },
      })
    : await api.delete('/api/print-logo');
  if (!response.ok()) fail(`${on ? 'PUT' : 'DELETE'} /api/print-logo: ${response.status()}`);
}

type Schemas = components['schemas'];

/** The statistics' tab Activity with the invented year of a club in place
 * of the service's answer: laps on the simulator do not count there. In a
 * page of its own, whose clock stands. */
async function activity(camera: Camera, from: Page) {
  const page = await from.context().newPage();
  await page.clock.setFixedTime(activityEvening);
  await page.route('**/api/statistics/activity*', (route) => route.fulfill({ json: activityYear }));
  await open(page, '/statistics');
  await page.getByLabel('Period').selectOption('this_year');
  await page.getByRole('tab', { name: 'Activity' }).click();
  await page.getByText('Most race days').waitFor();
  await camera.shot(
    page,
    'race-control/statistics-activity.png',
    'Public → Statistics, Activity tab with the totals, the laps per month and the lists',
    { height: 1310 },
  );
  await page.close();
}

/** The lap log with invented laps in place of the service's answers: it
 * keeps none of the simulator's, which drives the runs of this script. */
async function lapLog(camera: Camera, page: Page) {
  const track = { id: 'club-track', name: 'Club track' };
  const names = drivers.map((driver) => `${driver.first_name} ${driver.last_name}`);
  const lap = (
    secondsAgo: number,
    lane: number,
    ms: number,
    own: Partial<Schemas['LoggedLap']>,
  ) => ({
    id: secondsAgo * 10 + lane,
    // A fixed evening, so the picture is the same each time.
    ended_at: new Date(Date.UTC(2026, 11, 18, 20, 30) - secondsAgo * 1000).toISOString(),
    time_known: true,
    clock_behind: false,
    off_pace: false,
    kind: 'race' as const,
    state: 'counted' as const,
    origin: 'measured' as const,
    result: null,
    run_name: null,
    heat: null,
    track,
    race_profile: null,
    lane,
    number: null,
    laps: 1,
    time_ms: ms,
    sectors_ms: [],
    paused_ms: 0,
    speed_mm_s: null,
    driver: null,
    team: null,
    car: null,
    scale: null,
    length_mm: 14_000 + lane * 150,
    device: 'track',
    place: null,
    fuel: null,
    tires: null,
    tire_type: null,
    pace: null,
    rain: false,
    pit_stop: false,
    penalised: false,
    last: false,
    disqualified: false,
    ...own,
  });
  const seat = (i: number, number: number) => ({
    number,
    driver: { id: i + 1, name: names[i] ?? '' },
    car: { id: i + 1, name: cars[i]?.name ?? '' },
  });
  const page1 = {
    laps: [
      lap(5, 2, 6_842, { kind: 'free', state: 'free' }),
      lap(12, 2, 6_917, { kind: 'free', state: 'free' }),
      lap(310, 1, 6_204, { ...seat(0, 10), result: 1, run_name: raceName }),
      lap(311, 2, 6_377, { ...seat(1, 10), result: 1, run_name: raceName }),
      lap(316, 1, 6_188, { ...seat(0, 9), result: 1, run_name: raceName }),
      lap(317, 2, 6_402, { ...seat(1, 9), result: 1, run_name: raceName, state: 'deducted' }),
      lap(900, 3, 6_530, { ...seat(2, 4), kind: 'practice', state: 'discarded' }),
    ],
    older: null,
  } satisfies Schemas['LapsPage'];
  const none = { laps: 0, counted: 0, time_ms: 0, distance_mm: 0, without_length: 0 };
  const summary = {
    totals: {
      laps: 1_284,
      counted: 1_102,
      time_ms: 8_243_000,
      distance_mm: 18_361_000,
      without_length: 0,
    },
    deleted: none,
  } satisfies Schemas['LapsSummary'];
  const answers: [string, unknown][] = [
    ['**/api/laps', page1],
    ['**/api/laps/totals', summary],
    ['**/api/laps/tracks', [track]],
  ];
  for (const [url, json] of answers) await page.route(url, (route) => route.fulfill({ json }));
  await open(page, '/lap-log');
  await page.getByText('Free driving').nth(1).waitFor();
  await camera.shot(
    page,
    'race-control/lap-log.png',
    'Lap log page with the filters, the totals and laps of a race, a discarded run and free driving',
    { height: 980 },
  );
  for (const [url] of answers) await page.unroute(url);
}

/** A display showing the slide show's fun fact and one with its quiz
 * question: invented ones, as the few races driven here are not enough
 * for any. */
async function funFact(camera: Camera, browser: Browser, base: string, api: APIRequestContext) {
  const show = await call<components['schemas']['Slideshow']>(api, 'GET', '/api/slideshow');
  const fact: components['schemas']['FunFact'] = {
    kind: 'distance',
    driver: null,
    year: null,
    metres: 1_265_850,
    approximate: false,
    comparison: { place: 'marathon', times: 30 },
    scaled: { scale: 32, metres: 40_507_200, comparison: { place: 'earth', times: 1 } },
  };
  const [mia, jonas, elena, tom] = drivers.map((driver, index) => ({
    kind: 'driver' as const,
    driver: {
      id: index + 1,
      name: `${driver.first_name} ${driver.last_name}`,
      short_name: driver.short_name,
    },
  }));
  let quiz: components['schemas']['QuizSlide'] | null = null;
  const context = await browser.newContext({
    baseURL: base,
    viewport: designSize,
    locale: 'en-US',
    colorScheme: 'dark',
    timezoneId: 'Europe/Berlin',
  });
  const page = await context.newPage();
  await page.route('**/api/slideshow?*', (route) =>
    route.fulfill({
      json: {
        ...show,
        settings: { ...show.settings, slide_s: 300, wait_s: 0 },
        fun_fact: quiz === null ? fact : null,
        quiz,
        records: null,
        results: [],
        series: [],
        highlights: [],
        images: [],
        signup: null,
      },
    }),
  );
  await open(page, viewPath('tv'));
  await page.locator('.fact').waitFor();
  await camera.shot(
    page,
    'race-control/race-views-fun-fact.png',
    'Slide show on the TV big screen with a fun fact',
  );
  quiz = {
    fact: {
      kind: 'winning_streak',
      driver: elena.driver,
      wins: 7,
      first: '2026-09-12',
      last: '2026-11-14',
      running: false,
    },
    answers: [jonas, elena, mia, tom],
    right: 1,
    question_s: 1,
    answer_s: 300,
  };
  await open(page, viewPath('tv'));
  await page.locator('.quiz.answered').waitFor();
  await camera.shot(
    page,
    'race-control/race-views-quiz.png',
    'Slide show on the TV big screen with a quiz question and its answer',
  );
  await context.close();
}

/** Race control's slide show page with two own images. */
async function slideShow(camera: Camera, api: APIRequestContext, page: Page) {
  for (const image of [
    poster('#0f172a', '#1e3a8a', 'Club night', 'Every Thursday from 7 pm'),
    poster('#f59e0b', '#dc2626', 'Winter classic', 'Four lanes · 50 laps · guests welcome'),
  ]) {
    const response = await api.post('/api/slideshow/images', {
      data: Buffer.from(image),
      headers: { 'content-type': 'image/svg+xml' },
    });
    if (!response.ok()) fail(`POST /api/slideshow/images: ${response.status()}`);
  }
  await open(page, '/slideshow');
  await camera.shot(
    page,
    'race-control/race-views-slideshow.png',
    'Race control → Slide show with the slides, the times and two own images',
    { height: 1280 },
  );
}

/** The speech settings with a Piper voice that is already on this
 * computer: `SLOTPILOT_SCREENSHOT_VOICE` names its model (`<name>.onnx`,
 * the config `<name>.onnx.json` beside it), which is uploaded like a voice
 * without internet. The service speaks a few announcements with it, as for
 * a display with sound. `SLOTPILOT_PIPER` may name a stand-in for Piper
 * ("Screenshots" in `docs/development/building.md`). Without a voice the
 * page is not taken, as its numbers would mean nothing. */
async function speechSettings(camera: Camera, api: APIRequestContext, page: Page) {
  const model = process.env.SLOTPILOT_SCREENSHOT_VOICE;
  if (!model) {
    console.log(
      '- race-control/speech-settings.png, intro/speech.png: no SLOTPILOT_SCREENSHOT_VOICE, not taken',
    );
    return;
  }
  if (!['race-control/speech-settings.png', 'intro/speech.png'].some((f) => f.includes(filter))) {
    return;
  }
  const file = (path: string) => ({
    name: path.split(/[\\/]/).pop() ?? path,
    mimeType: 'application/octet-stream',
    buffer: readFileSync(path),
  });
  const upload = await api.post('/api/settings/speech/voices/upload', {
    multipart: { model: file(model), config: file(`${model}.json`) },
    timeout: 120_000,
  });
  if (!upload.ok()) fail(`Uploading the voice: ${upload.status()} ${await upload.text()}`);
  for (const text of ['Mia: fastest lap', 'Final lap', 'Jonas leads']) {
    const spoken = await api.get(`/api/speech?lang=en&text=${encodeURIComponent(text)}`, {
      timeout: 60_000,
    });
    if (!spoken.ok()) fail(`Speaking "${text}": ${spoken.status()}`);
  }
  await open(page, '/speech-settings');
  await camera.shot(
    page,
    'race-control/speech-settings.png',
    'Admin → Settings → Speech output, General tab',
    { height: 1060 },
  );
  await camera.intro(page, 'speech', {
    // Wide enough for every column of the table; wider, the cut would end
    // in the heading below it.
    window: { width: 900, height: 1000 },
    around: ['[role=tablist]', '.data-table'],
    pad: 12,
  });
}

// ---------------------------------------------------------------------------
// Main

async function main() {
  if (!existsSync(join(uiDir, 'dist', 'index.html'))) {
    fail('No built UI in ui/dist/; run `pnpm build` first.');
  }
  const executablePath = findBrowser();
  const binary = buildServer();
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const dataDir = newDataDir();
  let server: ChildProcess | null = null;
  let browser: Browser | null = null;
  const markers = findMarkers();
  const camera = new Camera(markers, findPictures());
  // A system service on Linux in a club's network, in place of this run's
  // own folder and address (see `retouch`).
  const realInstallation = '/var/lib/slotpilot';
  camera.swaps = [
    [base, displayAddress],
    [`127.0.0.1:${port}`, '0.0.0.0:8080'],
    ['127.0.0.1', new URL(displayAddress).hostname],
    [realpathSync(dataDir), realInstallation],
    [dataDir, realInstallation],
  ];
  const removeData = () => removeDataDir(dataDir);
  process.once('SIGINT', () => {
    server?.kill();
    removeData();
    process.exit(130);
  });
  try {
    console.log(`Service on ${base}, data in ${dataDir}, browser ${executablePath}`);
    server = startServer(binary, port, dataDir);
    await waitForServer(base, server);
    browser = await chromium.launch({ executablePath });
    await tour(browser, base, camera, dataDir);
    await networkSettings(browser, binary, camera);
    await seriesPackage(browser, binary, camera);
  } finally {
    await browser?.close();
    if (server !== null) await stopServer(server);
    removeData();
  }

  const files = [...camera.taken.values()];
  const shown = files.filter((file) => camera.pictured(file)).length;
  console.log(
    `\nTook ${files.length} shot(s) for the handbook, ${shown} of them already in its pages.`,
  );
  if (filter !== '') console.log(`(Only shots whose file name contains "${filter}".)`);
  console.log(`${markers.length} marker(s) still open:`);
  const open = (marker: Marker) => {
    const file = camera.taken.get(marker.text);
    const taken = file === undefined ? '' : `  (taken: ${file})`;
    console.log(`  ${marker.file}:${marker.line}  ${marker.text}${taken}`);
  };
  markers.forEach(open);
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
