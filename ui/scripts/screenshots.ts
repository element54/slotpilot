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
// and deletes the folder. It never touches a real installation.
//
// `pnpm screenshots <text>` takes only the shots whose file name contains
// the text (`pnpm screenshots readme`: the README's); the service is seeded
// the same way.
//
// TODO, markers without a shot yet:
// - Outside the browser: the tray menu on Linux, the macOS menu bar, the
//   Windows installer.
// - Need a device: the OSRP devices page and a device's Settings and
//   Firmware tabs, the connector test with an OSRP device (the firmware's
//   `osc_sim` could stand in), the track profile test.
// - Need more profile set-up: the track profile editor's Devices tab with two
//   devices and its Start lights tab with an LED matrix, a race in heats
//   (setup, results list), a tournament bracket, rain with tires, a series,
//   race evenings (template, plan, overview), the slide show with own images.
// - The network settings with an address worked out: the service here
//   listens on this computer only, so there is none.

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { randomUUID } from 'node:crypto';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, type APIRequestContext, type Browser, type Page } from 'playwright';

const uiDir = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repoDir = resolve(uiDir, '..');
const handbookDir = join(repoDir, 'docs', 'user', 'src');
const imagesDir = join(handbookDir, 'images');
const readmeImagesDir = join(repoDir, 'assets', 'screenshots');
const viewport = { width: 1280, height: 800 };
const adminName = 'admin';
/** The password of both users; made anew each time, since the service
 * listens only for the few minutes the script runs. */
const password = randomUUID();
const marshalName = 'marshal';
const displayAddress = 'http://192.168.1.20:8080';
const filter = process.argv[2] ?? '';

// ---------------------------------------------------------------------------
// Browser

/** Names of a Chromium or Chrome program looked for on the `PATH`. */
const browserNames = [
  'chromium',
  'chromium-browser',
  'google-chrome',
  'google-chrome-stable',
  'chrome',
];

/** Places of Chrome and Chromium outside the `PATH` (macOS, Windows). */
const browserPaths = [
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Chromium.app/Contents/MacOS/Chromium',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
  'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
];

/** The browser to use: `SLOTPILOT_SCREENSHOT_BROWSER`, else Playwright's
 * own Chromium if installed, else one found on this machine. Downloads
 * nothing. */
function findBrowser(): string {
  const chosen = process.env.SLOTPILOT_SCREENSHOT_BROWSER;
  if (chosen) {
    if (!existsSync(chosen))
      fail(`SLOTPILOT_SCREENSHOT_BROWSER names ${chosen}, which does not exist.`);
    return chosen;
  }
  const own = chromium.executablePath();
  if (existsSync(own)) return own;
  const dirs = (process.env.PATH ?? '').split(process.platform === 'win32' ? ';' : ':');
  for (const name of browserNames) {
    for (const dir of dirs) {
      for (const file of [join(dir, name), join(dir, `${name}.exe`)]) {
        if (dir !== '' && existsSync(file)) return file;
      }
    }
  }
  const found = browserPaths.find((path) => existsSync(path));
  if (found) return found;
  return fail(
    'No Chromium or Chrome found. Install one, or point SLOTPILOT_SCREENSHOT_BROWSER at its\n' +
      "program, or install Playwright's own Chromium with `pnpm exec playwright install chromium`.",
  );
}

// ---------------------------------------------------------------------------
// Service

/** A port nobody listens on right now. */
function freePort(): Promise<number> {
  return new Promise((done, failed) => {
    const server = createServer();
    server.on('error', failed);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      const port = typeof address === 'object' && address !== null ? address.port : 0;
      server.close(() => done(port));
    });
  });
}

/** The service's debug binary, built from the workspace first. */
function buildServer(): string {
  console.log('Building slotpilot-server …');
  const built = spawnSync('cargo', ['build', '-p', 'slotpilot-server'], {
    cwd: repoDir,
    stdio: 'inherit',
  });
  if (built.status !== 0) fail('`cargo build -p slotpilot-server` failed.');
  const targetDir = process.env.CARGO_TARGET_DIR
    ? resolve(repoDir, process.env.CARGO_TARGET_DIR)
    : join(repoDir, 'target');
  const binary = join(
    targetDir,
    'debug',
    `slotpilot-server${process.platform === 'win32' ? '.exe' : ''}`,
  );
  if (!existsSync(binary)) fail(`No service binary at ${binary}.`);
  return binary;
}

/** The service's last console lines, shown if it ends too soon. */
const serverOutput: string[] = [];

/** Starts the service on `port` with `dataDir`, serving the built UI;
 * `-v`, so its log page has a few lines to show. */
function startServer(binary: string, port: number, dataDir: string): ChildProcess {
  const env = { ...process.env };
  delete env.RUST_LOG;
  const server = spawn(binary, ['--no-browser', '-v'], {
    cwd: repoDir,
    env: {
      ...env,
      SLOTPILOT_ADDR: `127.0.0.1:${port}`,
      SLOTPILOT_DATA_DIR: dataDir,
      SLOTPILOT_UI_DIR: join(uiDir, 'dist'),
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const keep = (chunk: Buffer) => {
    serverOutput.push(...chunk.toString().split('\n'));
    serverOutput.splice(0, Math.max(0, serverOutput.length - 40));
  };
  server.stdout?.on('data', keep);
  server.stderr?.on('data', keep);
  return server;
}

/** Waits until the service answers. */
async function waitForServer(base: string, server: ChildProcess) {
  for (let i = 0; i < 300; i++) {
    if (server.exitCode !== null) {
      fail(`The service ended at once (exit code ${server.exitCode}):\n${serverOutput.join('\n')}`);
    }
    try {
      if ((await fetch(`${base}/api/me`)).ok) return;
    } catch {
      // Not listening yet.
    }
    await sleep(100);
  }
  fail('The service did not answer within 30 s.');
}

// ---------------------------------------------------------------------------
// Helpers

function fail(message: string): never {
  throw new Error(message);
}

const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** The JSON answer of a request, failing on an error status. */
async function call<T = unknown>(
  api: APIRequestContext,
  method: 'GET' | 'POST' | 'PUT',
  path: string,
  body?: unknown,
): Promise<T> {
  const response = await api.fetch(path, { method, data: body });
  if (!response.ok()) {
    fail(`${method} ${path}: ${response.status()} ${await response.text()}`);
  }
  const text = await response.text();
  return (text === '' ? null : JSON.parse(text)) as T;
}

/** Sends a race control command (`POST /api/commands`). */
const command = (api: APIRequestContext, body: Record<string, unknown>) =>
  call(api, 'POST', '/api/commands', body);

interface Standing {
  lane: number;
  laps: number;
  finished: boolean;
}
interface Snapshot {
  state: 'setup' | 'running' | 'paused' | 'between_runs' | 'over';
  start_lights: { red: number; green: boolean; yellow: boolean } | null;
  standings: Standing[];
}

/** Follows the race over the WebSocket, keeping the last snapshot. */
class RaceWatch {
  snapshot: Snapshot | null = null;
  readonly #socket: WebSocket;

  constructor(base: string) {
    this.#socket = new WebSocket(`${base.replace(/^http/, 'ws')}/ws?display=screenshots`);
    this.#socket.addEventListener('message', (event) => {
      const message = JSON.parse(String(event.data)) as { type: string } & Snapshot;
      if (message.type === 'snapshot') this.snapshot = message;
    });
  }

  /** Waits until `ready` holds for the last snapshot. */
  async until(what: string, ready: (snapshot: Snapshot) => boolean, timeoutMs = 60_000) {
    const end = Date.now() + timeoutMs;
    while (this.snapshot === null || !ready(this.snapshot)) {
      if (Date.now() > end) fail(`Timed out waiting for ${what}.`);
      await sleep(50);
    }
  }

  close() {
    this.#socket.close();
  }
}

/** A lane's car on the simulator: lap times around `lapMs`. */
interface Car {
  lane: number;
  lapMs: number;
}

interface DriveOptions {
  /** Whether the sensor bounces at the car's `pass`-th pass (a second
   * pass at once, which does not count). */
  bounce?: (lane: number, pass: number) => boolean;
  /** Whether the sensor misses the car's `pass`-th pass, so that lap and
   * the next become one. */
  miss?: (lane: number, pass: number) => boolean;
  /** Called after each pass with the lane's laps as the service counts
   * them. */
  onLap?: (lane: number, laps: number) => Promise<void>;
}

/** Drives `cars` on the simulator once the lights are out, until each lane
 * has `laps` laps or the run is over. Lap times vary a little around each
 * car's own. */
async function drive(
  api: APIRequestContext,
  watch: RaceWatch,
  cars: Car[],
  laps: number,
  options: DriveOptions = {},
) {
  await watch.until(
    'the start',
    (s) => s.state === 'running' && (s.start_lights === null || s.start_lights.red === 0),
  );
  const lapsOf = (lane: number) =>
    watch.snapshot?.standings.find((standing) => standing.lane === lane)?.laps ?? 0;
  // A seeded wobble, so every run of the script drives alike.
  let seed = 7;
  const wobble = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647 - 0.5;
  };
  const start = Date.now();
  // The grid is past the line: the first pass ends lap 1.
  const next = cars.map((car) => start + car.lapMs + 400 + car.lane * 90);
  const passes = cars.map(() => 0);
  const pass = async (lane: number) => {
    await command(api, { type: 'sim_pass', lane });
    await command(api, { type: 'sim_leave', lane });
  };
  while (watch.snapshot?.state !== 'over' && cars.some((car) => lapsOf(car.lane) < laps)) {
    const now = Date.now();
    for (const [i, car] of cars.entries()) {
      if (now < next[i] || lapsOf(car.lane) >= laps) continue;
      passes[i] += 1;
      next[i] = now + car.lapMs + Math.round(wobble() * 500);
      if (options.miss?.(car.lane, passes[i])) continue;
      await pass(car.lane);
      if (options.bounce?.(car.lane, passes[i])) {
        await sleep(120);
        await pass(car.lane);
      }
      if (options.onLap) {
        await sleep(150);
        await options.onLap(car.lane, lapsOf(car.lane));
      }
    }
    await sleep(20);
  }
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
}

class Camera {
  /** The handbook's shots taken, by marker text: the file written. */
  readonly taken = new Map<string, string>();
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

  async #take(page: Page, path: string, options: ShotOptions) {
    mkdirSync(dirname(path), { recursive: true });
    // Race control's notices pop up over whatever is below them.
    await page.addStyleTag({ content: '.notices { display: none !important; }' });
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

const drivers = [
  { first_name: 'Mia', last_name: 'Lindqvist', short_name: 'MLI' },
  { first_name: 'Jonas', last_name: 'Brandt', short_name: 'JBR' },
  { first_name: 'Elena', last_name: 'Ricci', short_name: 'ERI' },
  { first_name: 'Tom', last_name: 'Okafor', short_name: 'TOK' },
  { first_name: 'Sofia', last_name: 'Novak', short_name: 'SNO' },
  { first_name: 'Ben', last_name: 'Hartley', short_name: 'BHA' },
];

const cars = [
  { name: 'Blue Arrow', maker: 'Acme', model: 'GT3 Coupé', class: 'GT3', scale: 32 },
  { name: 'Red Comet', maker: 'Acme', model: 'LMP Prototype', class: 'LMP', scale: 32 },
  { name: 'Green Hornet', maker: 'Rapido', model: 'Touring 2000', class: 'Touring', scale: 32 },
  { name: 'Yellow Bolt', maker: 'Rapido', model: 'GT Sport', class: 'GT3', scale: 32 },
];

const fourLanes = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Club track',
  grid: 'past_line',
  devices: [{ id: 'simulator', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
  lanes: [
    { color: '#3b82f6', min_lap_s: 1.5 },
    { color: '#ef4444', min_lap_s: 1.5 },
    { color: '#22c55e', min_lap_s: 1.5 },
    { color: '#eab308', min_lap_s: 1.5 },
  ],
};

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
    await call(context.request, 'POST', '/api/login', { name: user, password });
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
  { phone = false, still = false } = {},
) {
  const context = await browser.newContext({
    baseURL: base,
    viewport: size,
    deviceScaleFactor: phone ? 2 : 1,
    isMobile: phone,
    hasTouch: phone,
    locale: 'en-US',
    colorScheme: 'dark',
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

async function tour(browser: Browser, base: string, camera: Camera) {
  const { context, api, page } = await openContext(browser, base);

  // A fresh installation: the page that creates the first administrator.
  await open(page, '/');
  await page.getByRole('textbox').first().waitFor();
  await camera.shot(
    page,
    'operations/create-administrator.png',
    'the page Create administrator on a fresh installation',
  );
  await call(api, 'POST', '/api/setup', { name: adminName, password });
  // Links and QR codes as a club's network would have them; the service
  // itself listens on this computer only.
  await call(api, 'PUT', '/api/settings/display-address', { fixed: displayAddress });
  await open(page, '/');
  await camera.shot(
    page,
    'getting-started/first-race-setup.png',
    'Race page right after creating the administrator, in setup with the default profiles chosen',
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
    await racing(browser, base, camera, { api, page, watch, driverIds, carIds, team: team.id });
  } finally {
    watch.close();
  }
  await adminPages(camera, api, page);
  await context.close();
}

interface Seeded {
  api: APIRequestContext;
  page: Page;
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
    { height: 880 },
  );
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
    { height: 1000 },
  );
  const marshal = await openContext(browser, base, marshalName);
  await open(marshal.page, '/');
  await camera.shot(
    marshal.page,
    'race-control/practice-qualifying-race-setup.png',
    'Race page in setup, logged in as race control, with kind, profiles and lane table',
    { height: 1140 },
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
  // dark, on a phone and on the vintage board, and its winner screen (the
  // winner's card beside the list of four) on a display that reduces
  // motion, so no confetti covers it.
  await command(api, { type: 'select_kind', kind: 'race' });
  const tv = await openContext(browser, base);
  await open(tv.page, '/view/tv');
  const wide = { width: 1600, height: 900 };
  const readmeViews = {
    tv: await openDisplay(browser, base, '/view/tv?theme=dark', wide),
    phone: await openDisplay(
      browser,
      base,
      '/view/phone?lanes=1,2&theme=dark',
      { width: 390, height: 780 },
      { phone: true },
    ),
    vintage: await openDisplay(browser, base, '/view/vintage?lanes=1,2', wide),
    winner: await openDisplay(browser, base, '/view/tv?theme=dark', wide, { still: true }),
  };
  await open(page, '/');
  await command(api, { type: 'start' });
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
      await camera.readme(readmeViews.vintage.page, 'vintage');
      await camera.readme(page, 'race-control', wide);
      await camera.shot(
        page,
        'race-control/practice-qualifying-race-commands.png',
        'Race page command bar while a race runs, with Pause, End with result, Restart and Discard',
        { element: 'nav.controls' },
      );
      await camera.shot(
        page,
        'race-control/penalties-panel.png',
        'Race page penalties panel with the catalog buttons, the free form and the list of penalties given',
        { element: 'section.penalties' },
      );
      await camera.shot(
        page,
        'race-control/corrections-panel.png',
        'Race page lap corrections panel with a split lap in the list',
        { element: 'section.corrections' },
      );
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
  await open(page, `/results/${race.id}/certificates`);
  await camera.shot(
    page,
    'race-control/certificates.png',
    'the certificates of a race, the design previews, the texts and For whom',
  );
  await open(page, '/records');
  await camera.shot(
    page,
    'race-control/records.png',
    'Public → Records, the track record at the top and the Drivers tab',
  );
  await open(page, '/statistics');
  await camera.shot(
    page,
    'race-control/statistics.png',
    'Public → Statistics, Drivers tab with the filter above and the teams below',
  );

  // A replay at twice the speed on every display; race control's own
  // display shows the replay bar while the mouse moves.
  await tv.context.close();
  const display = await page.context().newPage();
  await open(display, '/view/tv');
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
}

/** The winner screen with three drivers on the podium and a new track
 * record: a short race on a track of three lanes after a slower practice
 * on it. Last of the runs, so the pages above show only the four lanes. */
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

  await command(api, { type: 'select_kind', kind: 'race' });
  const tv = await openContext(browser, base, undefined, true);
  await open(tv.page, '/view/tv');
  await command(api, { type: 'start' });
  await drive(api, watch, three, 5);
  await watch.until('the race to end', (s) => s.state === 'over');
  // Until the winner screen is in place.
  await sleep(1500);
  await camera.shot(
    tv.page,
    'race-control/race-views-winner.png',
    'the winner screen of a race with three drivers on the podium and a new track record',
  );
  await tv.context.close();
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');
}

/** Pages of administrators and race control that need no run. */
async function adminPages(camera: Camera, api: APIRequestContext, page: Page) {
  await open(page, '/view');
  await page.getByRole('tab', { name: 'Set up a view' }).click();
  await camera.shot(
    page,
    'race-control/race-views-chooser.png',
    'Displays → Set up a display, tab Set up a view, with the design tiles, lanes and the actions column',
  );

  await open(page, '/race-profiles/laps-10/edit');
  await page.getByRole('tab', { name: 'Race', exact: true }).click();
  await camera.shot(
    page,
    'race-control/race-profile-race.png',
    'race profile editor, Race tab of a lap race',
  );

  const tracks = await call<{ id: string; profile: { name: string } }[]>(api, 'GET', '/api/tracks');
  const club = tracks.find((track) => track.profile.name === fourLanes.name);
  await open(page, `/track-profiles/${club?.id ?? 'standard'}/edit`);
  await camera.shot(
    page,
    'race-control/track-profile-general.png',
    'track profile editor, General tab with name, grid, bouncing sensors and logo',
  );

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
  );

  await open(page, '/browser-settings');
  await camera.shot(page, 'operations/browser-settings.png', 'Browser settings page');
  await open(page, '/speech-settings');
  await camera.shot(
    page,
    'race-control/speech-settings.png',
    'Admin → Settings → Speech output, General tab',
  );
  await open(page, '/service');
  await camera.shot(
    page,
    'operations/service-page.png',
    'Service page with status, the restart and stop buttons and the log',
  );
  await camera.shot(
    page,
    'operations/logs-service-log.png',
    'Admin → Tools → Service, the Log box with a few lines',
    { element: 'section.panel:has(.log-box)' },
  );

  await call(api, 'POST', '/api/backup/auto/run');
  await open(page, '/backup');
  await page.getByRole('tab', { name: 'Automatic backups' }).click();
  await camera.shot(
    page,
    'operations/backup-automatic.png',
    'Admin → Tools → Backup, tab Automatic backups, with the status lines and the settings',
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
  const dataDir = mkdtempSync(join(tmpdir(), 'slotpilot-screenshots-'));
  let server: ChildProcess | null = null;
  let browser: Browser | null = null;
  const markers = findMarkers();
  const camera = new Camera(markers, findPictures());
  /** Deletes the data folder, and only ever the one made above. */
  const removeData = () => {
    if (dataDir.startsWith(tmpdir() + sep) && dataDir.includes('slotpilot-screenshots-')) {
      rmSync(dataDir, { recursive: true, force: true });
    }
  };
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
    await tour(browser, base, camera);
  } finally {
    await browser?.close();
    if (server !== null && server.exitCode === null) {
      server.kill();
      await new Promise((done) => server?.once('exit', done));
    }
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
