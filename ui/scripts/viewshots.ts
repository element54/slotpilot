// Pictures of every race view, taken the same way each time, and their
// comparison: to show that a change of the code behind the race views left
// every pixel as it was. Run by hand, never in CI (see "Comparing the race
// views" in `docs/development/building.md`):
//
//   pnpm viewshots <folder>                       take a run into <folder>
//   pnpm viewshots compare <a> <b> <diff>         compare run <b> with run <a>
//   pnpm viewshots compare <a> <a2> … <b> <diff>  … with several runs of the reference
//   pnpm viewshots compare --tolerance 0 …        … counting every change of a channel
//
// A run builds the UI and the service's debug binary, starts the service on
// a free port with a fresh data folder in the system's temporary folder,
// seeds it over the HTTP API (a race control user, four drivers on a
// four-lane track with a logo and the lanes' lengths, in setup; and the
// starter layout as a package, a race view of one's own) and takes the
// pictures `viewshots-lib.ts` lists: the previews of the sample race (the
// layout's last), the sample race replayed by each view on its own, and
// each view live. Then it seeds what certificates show (drivers with
// photos, cars with images, two saved teams, races imported into a series,
// the starter certificate design of one's own) and takes each certificate
// design in the print view, one printed page at a time.
// Each page runs on a stopped clock at a fixed time, with reduced motion
// and without animations, and is taken twice: pixels that differ between
// the two go into a mask beside the picture (`<name>.mask.png`). The folder
// gets `viewshots.json` with what was taken. Nothing is written into the
// repository, and a real installation is never touched.
//
// The comparison decodes the PNG files in the browser (no dependency of
// its own) and reports each picture. A pixel differs when a channel of it
// differs by more than `TOLERANCE` (2 of 255), the noise of drawing text
// and round edges from one run to the next. With several reference runs, the
// pixels in which they differ from each other count as masked too, as do
// the masks of every run. Pictures of `<b>` that differ outside the masks
// get a picture of the difference in `<diff>` (red: differs, blue:
// masked); the command ends with code 1 if any differs, is missing or new.

import { spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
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
import {
  allShots,
  certificateCars,
  certificateDrivers,
  certificateResult,
  certificateShots,
  certificateTeams,
  certificateTexts,
  pictureFunctions,
  sceneNames,
  TOLERANCE,
  type CertificateSeed,
  type SceneTimes,
  type Shot,
} from './viewshots-lib.ts';

const password = randomUUID();
const marshalName = 'marshal';
/** The time every page's clock stands at: a Saturday evening. */
const fixedTime = new Date('2026-06-13T19:00:00+02:00').getTime();
/** How many pages are taken at the same time. */
const jobs = Number(process.env.SLOTPILOT_VIEWSHOTS_JOBS ?? 4) || 4;

// ---------------------------------------------------------------------------
// Folders

/** `folder` made absolute; fails if it lies in the repository. */
function outside(folder: string, what: string): string {
  const path = resolve(folder);
  const inRepo = relative(repoDir, path);
  if (inRepo === '' || !(inRepo.startsWith('..') || isAbsolute(inRepo))) {
    fail(`The ${what} ${path} lies in the repository; give a folder outside it.`);
  }
  return path;
}

/** The PNG pictures of a run, without the masks. */
const picturesIn = (folder: string) =>
  existsSync(folder)
    ? readdirSync(folder)
        .filter((file) => file.endsWith('.png') && !file.endsWith('.mask.png'))
        .sort()
    : [];

const maskFile = (file: string) => file.replace(/\.png$/, '.mask.png');

/** The bytes of `folder/file`, or `null` if there is none. */
function readIf(folder: string, file: string): Buffer | null {
  const path = join(folder, file);
  return existsSync(path) ? readFileSync(path) : null;
}

// ---------------------------------------------------------------------------
// Pictures in the browser

const dataUrl = (png: Buffer) => `data:image/png;base64,${png.toString('base64')}`;

/** A blank page that decodes, compares and encodes pictures with the
 * functions of `viewshots-lib.ts`. */
async function picturePage(browser: Browser): Promise<Page> {
  const page = await browser.newPage();
  await page.addScriptTag({
    content: `${pictureFunctions}
async function decode(url) {
  const image = new Image();
  image.src = url;
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = image.naturalWidth;
  canvas.height = image.naturalHeight;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  context.drawImage(image, 0, 0);
  const data = context.getImageData(0, 0, canvas.width, canvas.height).data;
  return { width: canvas.width, height: canvas.height, data };
}
function encode(picture) {
  const canvas = document.createElement('canvas');
  canvas.width = picture.width;
  canvas.height = picture.height;
  const data = new ImageData(new Uint8ClampedArray(picture.data), picture.width, picture.height);
  canvas.getContext('2d').putImageData(data, 0, 0);
  return canvas.toDataURL('image/png').slice('data:image/png;base64,'.length);
}
/** The mask of the pixels in which two takes differ, as PNG in base64,
 * and how many there are. */
async function steadiness(first, second) {
  const a = await decode(first);
  const b = await decode(second);
  const diff = differingPixels(a, b);
  if (diff === null) return { error: 'the two takes differ in size' };
  let count = 0;
  for (const p of diff) count += p;
  return { count, mask: encode(maskPicture(diff, a.width, a.height)) };
}
/** Compares the run's picture with the first of the references, outside
 * the masks of all and the pixels in which the references differ. */
async function compareRun(references, run, tolerance) {
  const pictures = await Promise.all(references.map((ref) => decode(ref.png)));
  const [first] = pictures;
  const pixels = first.width * first.height;
  const masks = [];
  for (const [i, ref] of references.entries()) {
    if (i > 0) {
      const apart = differingPixels(first, pictures[i], tolerance);
      if (apart === null) return { result: 'reference', differing: 0, masked: 0 };
      masks.push(apart);
    }
    if (ref.mask !== null) masks.push(maskOf(await decode(ref.mask)));
  }
  const picture = await decode(run.png);
  if (run.mask !== null && picture.width === first.width && picture.height === first.height) {
    masks.push(maskOf(await decode(run.mask)));
  }
  const mask = unite(pixels, masks);
  const compared = comparePictures(first, picture, mask, tolerance);
  const size = picture.width + 'x' + picture.height;
  const was = first.width + 'x' + first.height;
  const diff =
    compared.result === 'differs' ? encode(diffPicture(picture, compared.diff, mask)) : null;
  return { result: compared.result, differing: compared.differing, masked: compared.masked, size, was, diff };
}`,
  });
  return page;
}

// ---------------------------------------------------------------------------
// The service

/** A track logo of plain shapes, so it looks the same everywhere. */
const trackLogo = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 60">
<rect x="2" y="2" width="116" height="56" rx="12" fill="#1e3a8a"/>
<path d="M14 44 C34 10, 54 10, 60 30 S86 50, 106 16" fill="none" stroke="#facc15" stroke-width="8"/>
<circle cx="60" cy="30" r="6" fill="#f8fafc"/>
</svg>`;

const drivers = [
  { first_name: 'Mia', last_name: 'Lindqvist', short_name: 'MLI' },
  { first_name: 'Jonas', last_name: 'Brandt', short_name: 'JBR' },
  { first_name: 'Elena', last_name: 'Ricci', short_name: 'ERI' },
  { first_name: 'Tom', last_name: 'Okafor', short_name: 'TOK' },
];

const cars = [
  { name: 'Blue Arrow', maker: 'Acme', model: 'GT3 Coupé', class: 'GT3', scale: 32 },
  { name: 'Red Comet', maker: 'Acme', model: 'LMP Prototype', class: 'LMP', scale: 32 },
  { name: 'Green Hornet', maker: 'Rapido', model: 'Touring 2000', class: 'Touring', scale: 32 },
  { name: 'Yellow Bolt', maker: 'Rapido', model: 'GT Sport', class: 'GT3', scale: 32 },
];

const clubTrack = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Club track',
  grid: 'past_line',
  devices: [{ id: 'simulator', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
  lanes: [
    { color: '#3b82f6', min_lap_s: 1.5, length_cm: 1250 },
    { color: '#ef4444', min_lap_s: 1.5, length_cm: 1310 },
    { color: '#22c55e', min_lap_s: 1.5, length_cm: 1370 },
    { color: '#eab308', min_lap_s: 1.5, length_cm: 1430 },
  ],
};

/** The name of the seeded layout, which its id is made from. */
const layoutName = 'Club layout';

/** The first administrator, race control's user, the club track with four
 * drivers on it, chosen, in setup, and the starter layout as a package
 * (before set A, which takes it): the times of the sample race's scenes,
 * the layout's id and the track as a result names it. */
async function seed(browser: Browser, base: string) {
  const context = await browser.newContext({ baseURL: base });
  const api = context.request;
  await setUpAdministrator(api, 'admin', password);
  await call(api, 'POST', '/api/users', { name: marshalName, password, role: 'race_control' });
  const track = await call<{ id: string; profile: { name: string; uuid: string } }>(
    api,
    'POST',
    '/api/tracks',
    clubTrack,
  );
  const logo = await api.put(`/api/tracks/${encodeURIComponent(track.id)}/logo`, {
    headers: { 'Content-Type': 'image/svg+xml' },
    data: Buffer.from(trackLogo),
  });
  if (!logo.ok()) fail(`PUT /api/tracks/${track.id}/logo: ${logo.status()} ${await logo.text()}`);
  await command(api, { type: 'select_track', id: track.id });
  await command(api, { type: 'select_kind', kind: 'race' });
  await command(api, { type: 'select_race', id: 'laps-10' });
  for (const [lane, driver] of drivers.entries()) {
    const { id } = await call<{ id: number }>(api, 'POST', '/api/drivers', driver);
    const car = await call<{ id: number }>(api, 'POST', '/api/cars', cars[lane]);
    await command(api, { type: 'assign_lane', lane, driver: id, car: car.id });
  }
  const layout = await call<{ id: string }>(api, 'POST', '/api/layouts', { name: layoutName });
  const sample = await call<{ scenes: { scene: string; at_ms: number }[] }>(
    api,
    'GET',
    '/api/preview/sample',
  );
  await context.close();
  const at: Partial<SceneTimes> = {};
  for (const scene of sceneNames) {
    const found = sample.scenes.find((entry) => entry.scene === scene);
    if (found === undefined) fail(`The sample race has no scene "${scene}".`);
    at[scene] = found.at_ms;
  }
  return {
    at: at as SceneTimes,
    layoutId: layout.id,
    track: { id: track.id, name: track.profile.name, uuid: track.profile.uuid },
  };
}

/** A driver's photo of plain shapes, in `color`. */
const driverPhoto = (
  color: string,
) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 100">
<rect width="80" height="100" fill="${color}"/>
<circle cx="40" cy="38" r="18" fill="#f1d3b3"/>
<path d="M8 100 C10 70, 70 70, 72 100 Z" fill="#1f2937"/>
</svg>`;

/** A car's image of plain shapes, in `color`. */
const carImage = (color: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 80">
<rect width="160" height="80" fill="#e5e7eb"/>
<path d="M14 52 L30 34 L70 26 L112 28 L146 44 L148 56 L14 58 Z" fill="${color}"/>
<circle cx="44" cy="58" r="10" fill="#111827"/>
<circle cx="120" cy="58" r="10" fill="#111827"/>
</svg>`;

const colors = ['#0ea5e9', '#a855f7', '#f97316', '#14b8a6'];

/** PUTs `svg` as the image at `path`. */
async function putSvg(api: APIRequestContext, path: string, svg: string) {
  const response = await api.put(path, {
    headers: { 'Content-Type': 'image/svg+xml' },
    data: Buffer.from(svg),
  });
  if (!response.ok()) fail(`PUT ${path}: ${response.status()} ${await response.text()}`);
}

/** What the certificates show, seeded after the race views were taken, as
 * it changes nothing they show: drivers of their own with photos and cars
 * with images, two saved teams of them, a driver series with the race on
 * `track` (the seeded track with its logo) and the same race on a track
 * profile that is gone, a team series with the race of the teams, the
 * races' certificate texts kept, and the starter certificate design of
 * one's own. */
async function seedCertificates(
  browser: Browser,
  base: string,
  track: { id: string; name: string; uuid: string },
) {
  const context = await browser.newContext({ baseURL: base });
  const api = context.request;
  await logIn(api, 'admin', password);
  const driverIds: number[] = [];
  for (const [i, driver] of certificateDrivers.entries()) {
    const { id } = await call<{ id: number }>(api, 'POST', '/api/drivers', driver);
    await putSvg(api, `/api/drivers/${id}/photo`, driverPhoto(colors[i]));
    driverIds.push(id);
  }
  for (const [i, car] of certificateCars.entries()) {
    const { id } = await call<{ id: number }>(api, 'POST', '/api/cars', car);
    await putSvg(api, `/api/cars/${id}/photo`, carImage(colors[i]));
  }
  for (const team of certificateTeams) {
    await call(api, 'POST', '/api/teams', {
      name: team.name,
      short_name: team.short_name,
      members: team.members.map((member) => driverIds[member]),
    });
  }
  const scheme = { points: [10, 8, 6, 5] };
  const imported = async (series: number, file: unknown) => {
    const { result } = await call<{ result: number }>(api, 'POST', `/api/series/${series}/import`, {
      file,
    });
    await call(api, 'PUT', `/api/results/${result}/certificate`, certificateTexts);
    return result;
  };
  const drivers = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Summer Cup',
    kind: 'drivers',
    scheme,
  });
  const race = await imported(drivers.id, certificateResult(track));
  const otherTrack = await imported(
    drivers.id,
    certificateResult({ id: 'gone-track', name: 'Old track' }),
  );
  const teams = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Team Cup',
    kind: 'teams',
    scheme,
  });
  const team = await imported(teams.id, certificateResult(track, true));
  // A certificate without the track's logo looks right, with the logo of the
  // theme or SlotPilot's: so make sure that the results have it.
  for (const [result, has] of [
    [race, true],
    [team, true],
    [otherTrack, false],
  ] as const) {
    const saved = await call<{ track_logo: string | null }>(api, 'GET', `/api/results/${result}`);
    if ((saved.track_logo !== null) !== has) {
      fail(`Result ${result} should have ${has ? 'the' : 'no'} track logo.`);
    }
  }
  const own = await call<{ id: string }>(api, 'POST', '/api/certificate-designs', {
    name: 'Club starter',
  });
  await context.close();
  const seed: CertificateSeed = { race, otherTrack, team, series: drivers.id, own: own.id };
  return seed;
}

// ---------------------------------------------------------------------------
// Taking a picture

/** What a page says once it shows what it is to show, as a string, as
 * this file is checked without the DOM's types: the app mounted, no
 * message that the race is still to come, fonts and pictures loaded. */
const readyScript = `(() => {
  const app = document.getElementById('app');
  if (app === null || app.childElementCount === 0) return false;
  if (document.querySelector('p.view-message') !== null) return false;
  if (document.fonts.status !== 'loaded') return false;
  return [...document.images].every((image) => image.complete);
})()`;

/** How many entries of the race's log the TV big screen and the timing
 * tower show. */
const logScript = `document.querySelectorAll('.tv .event, .events .event:not(.muted)').length`;

/** Chooses the certificate design `design` in the print view, by a click
 * event alone; true once it is chosen (a design of one's own is offered
 * once it is read). */
const chooseScript = (design: string) => `(() => {
  const input = [...document.querySelectorAll('input[name="certificate-design"]')].find(
    (input) => input.value === ${JSON.stringify(design)},
  );
  if (input === undefined) return false;
  if (!input.checked) input.click();
  return input.checked;
})()`;

/** How many pictures page `sheet` of the print view shows, all loaded;
 * -1 while there is no such page, it shows none (every design shows a
 * logo, which comes once it is known which of the chain loads) or one is
 * still loading. */
const sheetScript = (sheet: number) => `(() => {
  const page = document.querySelectorAll('.sheets .sheet')[${sheet}];
  if (page === undefined) return -1;
  const images = [...page.querySelectorAll('img')];
  return images.length > 0 && images.every((image) => image.complete) ? images.length : -1;
})()`;

/** Waits until page `sheet` of the print view shows its pictures and
 * their number has not changed for half a second: the photos and the
 * logo load one by one. */
async function sheetReady(page: Page, sheet: number, timeoutMs = 20_000) {
  const end = Date.now() + timeoutMs;
  let last = -1;
  let steady = 0;
  while (steady < 10) {
    if (Date.now() > end) fail(`${page.url()}: timed out waiting for certificate ${sheet + 1}.`);
    const count = Number(await page.evaluate(sheetScript(sheet)));
    steady = count > 0 && count === last ? steady + 1 : 0;
    last = count;
    await sleep(50);
  }
}

async function until(page: Page, what: string, script: string, timeoutMs = 20_000) {
  const end = Date.now() + timeoutMs;
  while (!(await page.evaluate(script))) {
    if (Date.now() > end) fail(`${page.url()}: timed out waiting for ${what}.`);
    await sleep(50);
  }
}

/** Opens `shot` in a context of its own, ready to be taken. */
async function prepare(browser: Browser, base: string, shot: Shot) {
  const context = await browser.newContext({
    baseURL: base,
    viewport: shot.size,
    deviceScaleFactor: 1,
    locale: 'en-US',
    colorScheme: shot.scheme,
    timezoneId: 'Europe/Berlin',
    reducedMotion: 'reduce',
  });
  if (shot.login) await logIn(context.request, marshalName, password);
  const page = await context.newPage();
  // A certificate as printed: only the pages, on white paper.
  if (shot.certificate !== undefined) await page.emulateMedia({ media: 'print' });
  await page.clock.install({ time: fixedTime });
  await page.clock.pauseAt(fixedTime + 1000);
  await page.goto(shot.path);
  await until(page, 'the view', readyScript);
  if (shot.certificate !== undefined) {
    const { design, sheet } = shot.certificate;
    await until(page, `the design ${design}`, chooseScript(design));
    await sheetReady(page, sheet);
  }
  if (shot.arm) {
    // Without moving the mouse, which would show the menu button.
    await page.locator('.arm-screen button').dispatchEvent('click');
    await until(page, 'the arm screen to go', `document.querySelector('.arm-screen') === null`);
  }
  return { context, page };
}

/** Takes `page` twice into `folder/<shot.file>`, the pixels that differ
 * between the two takes into its mask; returns their number. */
async function take(page: Page, pictures: Page, folder: string, shot: Shot): Promise<number> {
  await page.evaluate('document.fonts.ready');
  await sleep(300);
  const options = { animations: 'disabled', caret: 'hide' } as const;
  // A certificate: its printed page alone.
  const capture = () =>
    shot.certificate === undefined
      ? page.screenshot(options)
      : page.locator('.sheets .sheet').nth(shot.certificate.sheet).screenshot(options);
  const first = await capture();
  await sleep(300);
  const second = await capture();
  writeFileSync(join(folder, shot.file), first);
  if (first.equals(second)) return 0;
  const steady = (await pictures.evaluate(
    ([a, b]) =>
      (
        globalThis as unknown as {
          steadiness(
            a: string,
            b: string,
          ): Promise<{ count?: number; mask?: string; error?: string }>;
        }
      ).steadiness(a, b),
    [dataUrl(first), dataUrl(second)],
  )) as { count?: number; mask?: string; error?: string };
  if (steady.error !== undefined) fail(`${shot.file}: ${steady.error}`);
  writeFileSync(join(folder, maskFile(shot.file)), Buffer.from(steady.mask ?? '', 'base64'));
  return steady.count ?? 0;
}

interface Taken {
  file: string;
  path: string;
  width: number;
  height: number;
  /** Pixels that differed between the two takes. */
  unsteady: number;
  /** Entries of the race's log shown, on the TV big screen and the tower. */
  log?: number;
}

async function shoot(
  browser: Browser,
  base: string,
  pictures: Page,
  folder: string,
  shot: Shot,
  before?: (page: Page) => Promise<void>,
): Promise<Taken> {
  let context: BrowserContext | null = null;
  try {
    const opened = await prepare(browser, base, shot);
    context = opened.context;
    await before?.(opened.page);
    const unsteady = await take(opened.page, pictures, folder, shot);
    const taken: Taken = { file: shot.file, path: shot.path, ...shot.size, unsteady };
    if (shot.view === 'tv' || shot.view === 'tower') {
      taken.log = Number(await opened.page.evaluate(logScript));
    }
    console.log(`✓ ${shot.file}${unsteady > 0 ? `  (${unsteady} unsteady pixels)` : ''}`);
    return taken;
  } finally {
    await context?.close();
  }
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

async function run(folder: string, filter: string) {
  if (existsSync(folder) && readdirSync(folder).length > 0) {
    fail(`${folder} is not empty; give a new or empty folder for a run.`);
  }
  mkdirSync(folder, { recursive: true });
  console.log('Building the UI …');
  const built = spawnSync(
    process.execPath,
    [join(uiDir, 'node_modules', 'vite', 'bin', 'vite.js'), 'build'],
    {
      cwd: uiDir,
      stdio: 'inherit',
    },
  );
  if (built.status !== 0) fail('`vite build` failed.');
  const executablePath = findBrowser();
  const binary = buildServer();
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const dataDir = newDataDir('viewshots');
  let server: ChildProcess | null = null;
  let browser: Browser | null = null;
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
    const { at, layoutId, track } = await seed(browser, base);
    const pictures = await picturePage(browser);
    const shots = allShots(at, layoutId).filter((shot) => shot.file.includes(filter));
    const steady = shots.filter((shot) => !shot.lost);
    const taken = await pool(steady, (shot) => shoot(browser!, base, pictures, folder, shot));
    // The certificates after the race views, as what they show is seeded
    // only now; before the lost connection, which stops the service.
    const certificates = await seedCertificates(browser, base, track);
    const papers = certificateShots(certificates).filter((shot) => shot.file.includes(filter));
    taken.push(...(await pool(papers, (shot) => shoot(browser!, base, pictures, folder, shot))));
    // Last, as the service stops for them: the page notices the lost
    // connection, and its clock runs on until it warns.
    for (const shot of shots.filter((shot) => shot.lost)) {
      const running = server;
      taken.push(
        await shoot(browser, base, pictures, folder, shot, async (page) => {
          await stopServer(running);
          await page.clock.runFor(3000);
          await until(page, 'the warning', `document.querySelector('.lost-warning') !== null`);
        }),
      );
    }
    writeFileSync(
      join(folder, 'viewshots.json'),
      `${JSON.stringify({ scenes: at, layout: layoutId, certificates, pictures: taken }, null, 2)}\n`,
    );
    const seconds = Math.round((Date.now() - started) / 1000);
    console.log(`\nTook ${taken.length} picture(s) into ${folder} in ${seconds} s.`);
    const unsteady = taken.filter((shot) => shot.unsteady > 0);
    if (unsteady.length > 0) {
      console.log(`${unsteady.length} with unsteady pixels, masked:`);
      for (const shot of unsteady) console.log(`  ${shot.file}: ${shot.unsteady}`);
    }
    const logs = taken.filter((shot) => (shot.log ?? 0) > 0);
    console.log(
      logs.length === 0
        ? 'The log of the TV big screen and the tower is empty in every picture.'
        : `The log shows entries in: ${logs.map((shot) => `${shot.file} (${shot.log})`).join(', ')}`,
    );
  } finally {
    await browser?.close();
    if (server !== null) await stopServer(server);
    removeDataDir(dataDir);
  }
}

// ---------------------------------------------------------------------------
// The comparison

interface Compared {
  result: 'same' | 'masked' | 'differs' | 'size' | 'reference';
  differing: number;
  masked: number;
  size: string;
  was: string;
  diff: string | null;
}

async function compare(
  references: string[],
  runFolder: string,
  diffFolder: string,
  tolerance: number,
) {
  for (const folder of [...references, runFolder]) {
    if (!existsSync(join(folder, 'viewshots.json')))
      fail(`${folder} holds no run (viewshots.json).`);
  }
  const before = picturesIn(references[0]);
  const after = picturesIn(runFolder);
  const files = [...new Set([...before, ...after])].sort();
  let browser: Browser | null = null;
  let pictures: Page | null = null;
  const counts = new Map<string, number>();
  const count = (what: string) => counts.set(what, (counts.get(what) ?? 0) + 1);
  try {
    for (const file of files) {
      const run = readIf(runFolder, file);
      const refs = references.map((folder) => readIf(folder, file));
      if (run === null) {
        console.log(`MISSING  ${file}: not in ${runFolder}`);
        count('missing');
        continue;
      }
      if (refs.some((ref) => ref === null)) {
        console.log(`NEW      ${file}: not in every reference`);
        count('new');
        continue;
      }
      const masks = [...references, runFolder].map((folder) => readIf(folder, maskFile(file)));
      if (masks.every((mask) => mask === null) && refs.every((ref) => ref!.equals(run))) {
        console.log(`same     ${file}`);
        count('same');
        continue;
      }
      browser ??= await chromium.launch({ executablePath: findBrowser() });
      pictures ??= await picturePage(browser);
      const compared = (await pictures.evaluate(
        ([refs, run, tolerance]) =>
          (
            globalThis as unknown as {
              compareRun(refs: unknown, run: unknown, tolerance: number): Promise<unknown>;
            }
          ).compareRun(refs, run, tolerance),
        [
          refs.map((png, i) => ({
            png: dataUrl(png!),
            mask: masks[i] === null ? null : dataUrl(masks[i]!),
          })),
          { png: dataUrl(run), mask: masks.at(-1) === null ? null : dataUrl(masks.at(-1)!) },
          tolerance,
        ] as const,
      )) as Compared;
      count(compared.result);
      switch (compared.result) {
        case 'same':
          console.log(`same     ${file}`);
          break;
        case 'masked':
          console.log(`same     ${file} (${compared.masked} masked pixels differ)`);
          break;
        case 'size':
          console.log(`SIZE     ${file}: ${compared.was} before, ${compared.size} now`);
          break;
        case 'reference':
          console.log(`REF      ${file}: the references differ in size`);
          break;
        case 'differs': {
          mkdirSync(diffFolder, { recursive: true });
          writeFileSync(join(diffFolder, file), Buffer.from(compared.diff ?? '', 'base64'));
          console.log(
            `DIFFERS  ${file}: ${compared.differing} pixels (${compared.masked} masked), ` +
              `see ${join(diffFolder, file)}`,
          );
          break;
        }
      }
    }
  } finally {
    await browser?.close();
  }
  const ok = (counts.get('same') ?? 0) + (counts.get('masked') ?? 0);
  const bad = files.length - ok;
  console.log(
    `\n${files.length} picture(s): ${ok} the same` +
      (bad === 0
        ? '.'
        : `, ${bad} not: ${['differs', 'size', 'missing', 'new', 'reference']
            .filter((what) => counts.has(what))
            .map((what) => `${counts.get(what)} ${what}`)
            .join(', ')}.`),
  );
  if (bad > 0) process.exitCode = 1;
}

// ---------------------------------------------------------------------------
// Main

const usage = `Usage:
  pnpm viewshots <folder> [<filter>]           take a run (or SLOTPILOT_VIEWSHOTS_DIR)
  pnpm viewshots compare [--tolerance <n>] <a> [<a2> …] <b> <diff>
      compare run <b> with the reference run(s); a channel may differ by <n> (${TOLERANCE})`;

async function main() {
  const args = process.argv.slice(2);
  if (args[0] === 'compare') {
    let folders = args.slice(1);
    let tolerance = TOLERANCE;
    if (folders[0] === '--tolerance') {
      tolerance = Number(folders[1]);
      if (!Number.isInteger(tolerance) || tolerance < 0 || tolerance > 255) fail(usage);
      folders = folders.slice(2);
    }
    if (folders.length < 3) fail(usage);
    const diff = outside(folders.at(-1)!, 'folder for the differences');
    const runFolder = resolve(folders.at(-2)!);
    await compare(
      folders.slice(0, -2).map((folder) => resolve(folder)),
      runFolder,
      diff,
      tolerance,
    );
    return;
  }
  const folder = args[0] ?? process.env.SLOTPILOT_VIEWSHOTS_DIR;
  if (folder === undefined || folder === '' || folder.startsWith('-')) fail(usage);
  await run(outside(folder, 'folder for the pictures'), args[1] ?? '');
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
