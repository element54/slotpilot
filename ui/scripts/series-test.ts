// The test of the package of a series (see "The series test" in
// `docs/development/releasing.md`): three clubs, each with an installation of
// its own, drive one series and send it round. Run by hand, never in CI:
//
//   pnpm series-test [--keep]
//
// It builds the service, copies it and starts it once for each club, with a
// data folder, a port, a track and drivers of its own. Everything goes over
// the HTTP API, as race control's browser does it, the races on the
// simulator:
//
// 1. A makes a series with four race days, drives the first and exports it.
// 2. B, who has some of the drivers already, imports it, drives the second
//    day with a guest, corrects a result and exports.
// 3. C, new to all of it, imports B's package, drives the third and exports.
// 4. A, who changed things meanwhile, imports C's package, with each answer
//    to the conflicts on copies of its data first.
// 5. A corrects a heat of B and exports, B and C import: the series is then
//    the same on all three.
// 6. On copies: packages that cross, come late or come twice, what is
//    refused, and a service killed while it imports.
// 7. On copies: a team renamed, a driver deleted, a match taken back, drivers
//    imported from a file in between, a race profile changed on both sides,
//    a closed series.
//
// Every step prints what was not as it should be; the exit code is 1 if
// there was anything. The data goes at the end unless `--keep` is given.

import type { ChildProcess } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import {
  constants,
  copyFileSync,
  cpSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { request, type APIRequestContext } from 'playwright';
import { cars as someCars, drive, fourLanes, RaceWatch } from './race.ts';
import {
  buildServer,
  call,
  command,
  fail,
  freePort,
  logIn,
  newDataDir,
  removeDataDir,
  setUpAdministrator,
  sleep,
  startServer,
  stopServer,
  waitForServer,
} from './service.ts';
import {
  changing,
  Checks,
  differences,
  few,
  itemsOf,
  parseArgs,
  picture,
  readPackage,
  sameForm,
  statuses,
  tone,
  uuidOf,
  withStatus,
  type Preview,
  type Tally,
} from './series-test-lib.ts';

const adminName = 'admin';
const password = randomUUID();

// ---------------------------------------------------------------------------
// Steps

let failed = 0;

/** Runs `work` as step `name` and prints how it went. A step that breaks off
 * has failed and gives `null`; those that build on it fail in their turn. */
async function step<T>(name: string, work: (see: Checks) => Promise<T>): Promise<T | null> {
  const see = new Checks();
  const began = Date.now();
  let made: T | null = null;
  try {
    made = await work(see);
  } catch (error) {
    see.problems.push(error instanceof Error ? error.message : String(error));
  }
  const took = `${((Date.now() - began) / 1000).toFixed(1)} s`;
  const notes = see.notes.length === 0 ? '' : `: ${see.notes.join('; ')}`;
  if (see.problems.length === 0) {
    console.log(`ok    ${name} (${see.count} checks, ${took})${notes}`);
  } else {
    failed += 1;
    console.log(`FAIL  ${name} (${took})${notes}`);
    for (const problem of see.problems) console.log(`        - ${problem}`);
  }
  return made;
}

/** What an earlier step made; fails if it broke off. */
const made = <T>(value: T | null, what: string): T => value ?? fail(`needs ${what}, which failed`);

// ---------------------------------------------------------------------------
// A club

interface Driver {
  id: number;
  name: string;
  short_name: string;
  spoken_name: string | null;
  birth_date: string | null;
  guest: boolean;
  preferred_car: number | null;
  /** Matched with a driver of another club. */
  connected: boolean;
  photo: string | null;
  melody: string | null;
}
interface Section {
  kind: string;
  race_profile: string;
  profile_name: string;
  status: string;
  run: string | null;
}
interface Day {
  id: number;
  status: string;
  name: string;
  started_at: string | null;
  current: number | null;
  sections: Section[];
  day: {
    date: string | null;
    track: string | null;
    foreign_track?: { uuid: string; name: string };
    cancelled: boolean;
    entrants: Entrant[];
    plan: { kind: string; race_profile: string }[];
  };
}
interface Entrant {
  driver: number;
  car?: number | null;
  team?: number | null;
  co_drivers?: number[];
}
interface Round {
  evening: number;
  name: string;
  date: string | null;
  race: number | null;
  qualifying: number | null;
}
interface SeriesDetail {
  series: {
    id: number;
    name: string;
    rounds: Round[];
    entrants: Entrant[];
    plan: { kind: string; race_profile: string }[];
  };
  table: {
    rows: { place: number; total: number; competitor: { name: string }; cells: unknown[] }[];
  };
}
interface ResultRow {
  id: number;
  run: string;
  kind: string;
  heat: { number: number; round: string } | null;
}
interface SavedResult {
  id: number;
  run: string;
  own_track: string | null;
  imported: boolean;
  counts_for_records: boolean;
  track_logo: string | null;
  /** Only in the answer to a change of a heat. */
  overall: { id: number; worked_out: boolean } | null;
  certificate: Record<string, string> | null;
  result: {
    kind: string;
    track: { name: string; uuid?: string; lanes?: { color: string }[] };
    entries: {
      position: number;
      lane: number | null;
      laps: number;
      driver: { id: number; name: string } | null;
    }[];
    corrections?: unknown[];
    penalties?: unknown[];
  };
}

/** How fast each driver is on the simulator: their lap times, in ms. */
const paces: Record<string, number> = {
  Mia: 150,
  Jonas: 165,
  Elena: 180,
  Tom: 195,
  Thomas: 195,
  Sofia: 210,
  Ben: 225,
  Greta: 175,
  Kim: 240,
};

const running = new Set<ChildProcess>();

/** Everything of a club goes below this folder. */
let workDir = '';
let binary = '';

/** A club with an installation of its own. */
class Club {
  readonly name: string;
  readonly dataDir: string;
  /** Its track profile's id and its race profile's. */
  track = '';
  race = '';
  #server: ChildProcess | null = null;
  #api: APIRequestContext | null = null;
  #watch: RaceWatch | null = null;

  constructor(name: string) {
    this.name = name;
    this.dataDir = join(workDir, name);
  }

  get api(): APIRequestContext {
    return this.#api ?? fail(`The service of ${this.name} does not run.`);
  }

  get watch(): RaceWatch {
    return this.#watch ?? fail(`The service of ${this.name} does not run.`);
  }

  async start() {
    mkdirSync(this.dataDir, { recursive: true });
    const port = await freePort();
    const base = `http://127.0.0.1:${port}`;
    this.#server = startServer(binary, port, this.dataDir);
    running.add(this.#server);
    await waitForServer(base, this.#server);
    this.#api = await request.newContext({ baseURL: base, timeout: 60_000 });
    this.#watch = new RaceWatch(base, 'series-test');
  }

  async stop(kill = false) {
    const server = this.#server;
    if (server === null) return;
    this.#watch?.close();
    if (kill) {
      const ended = new Promise((done) => server.once('exit', done));
      server.kill('SIGKILL');
      await ended;
    } else {
      await stopServer(server);
    }
    running.delete(server);
    await this.#api?.dispose();
    this.#server = this.#api = this.#watch = null;
  }

  /** Starts it again on its data, logged in. */
  async restart() {
    await this.start();
    await logIn(this.api, adminName, password);
  }

  /** Copies of the installation as it is now, one for each name, not
   * started. */
  async copies(...names: string[]): Promise<Club[]> {
    await this.stop();
    const clubs = names.map((name) => {
      const copy = new Club(name);
      cpSync(this.dataDir, copy.dataDir, { recursive: true, preserveTimestamps: true });
      copy.track = this.track;
      copy.race = this.race;
      return copy;
    });
    await this.restart();
    return clubs;
  }

  get<T>(path: string): Promise<T> {
    return call<T>(this.api, 'GET', path);
  }
  post<T>(path: string, body?: unknown): Promise<T> {
    return call<T>(this.api, 'POST', path, body);
  }
  put<T>(path: string, body?: unknown): Promise<T> {
    return call<T>(this.api, 'PUT', path, body);
  }

  /** The bytes at `path`, or `null` if there are none. */
  async bytes(path: string | null): Promise<Buffer | null> {
    if (path === null) return null;
    const response = await this.api.get(path);
    return response.ok() ? response.body() : null;
  }

  async putFile(path: string, type: string, data: Buffer) {
    const response = await this.api.put(path, { headers: { 'Content-Type': type }, data });
    if (!response.ok()) fail(`PUT ${path}: ${response.status()} ${await response.text()}`);
  }

  // --- Drivers

  drivers = () => this.get<Driver[]>('/api/drivers');

  /** The one driver called `name`, born in `year` if given. */
  async driver(name: string, year?: string): Promise<Driver> {
    const found = (await this.drivers()).filter(
      (driver) =>
        driver.name === name && (year === undefined || driver.birth_date?.startsWith(year)),
    );
    if (found.length !== 1) fail(`${this.name} has ${found.length} drivers called ${name}`);
    return found[0];
  }

  async changeDriver(name: string, changes: Record<string, unknown>) {
    const driver = await this.driver(name);
    await this.put(`/api/drivers/${driver.id}`, { ...driverInput(driver), ...changes });
  }

  // --- The series and its race days

  async series(name = seriesName): Promise<SeriesDetail> {
    const all = await this.get<{ id: number; name: string }[]>('/api/series');
    const found = all.filter((series) => series.name === name);
    if (found.length !== 1) fail(`${this.name} has ${found.length} series called ${name}`);
    return this.get<SeriesDetail>(`/api/series/${found[0].id}`);
  }

  /** The race day called `name` of the series. */
  async day(name: string, series = seriesName): Promise<Day> {
    const round = await this.round(name, series);
    return (await this.get<{ evening: Day }>(`/api/evenings/${round.evening}`)).evening;
  }

  async round(name: string, series = seriesName): Promise<Round> {
    const { rounds } = (await this.series(series)).series;
    return (
      rounds.find((round) => round.name === name) ??
      fail(`${this.name} has no race day ${name} in the series ${series}`)
    );
  }

  results = () => this.get<ResultRow[]>('/api/results');

  /** The results of the race day called `name`, in the order driven. */
  async resultsOf(name: string, series = seriesName): Promise<SavedResult[]> {
    const { sections } = await this.day(name, series);
    const runs = sections.map(({ run }) => run);
    const rows = (await this.results()).filter(({ run }) => runs.includes(run));
    rows.sort((a, b) => a.id - b.id);
    return Promise.all(rows.map(({ id }) => this.get<SavedResult>(`/api/results/${id}`)));
  }

  // --- Driving

  /** Begins the race day `day` and drives it to its end. */
  async driveDay(day: number, begin: Record<string, unknown> = {}) {
    await this.post(`/api/evenings/${day}/begin`, begin);
    for (;;) {
      await this.watch.until('setup', (s) => s.state === 'setup');
      const { evening } = await this.get<{ evening: Day }>(`/api/evenings/${day}`);
      if (evening.status !== 'under_way') return;
      const section = evening.sections[evening.current ?? 0];
      await command(this.api, { type: 'start' });
      await this.driveRun(section.kind === 'practice');
    }
  }

  /** Drives the run started, with its heats or groups, back to setup; a
   * practice for two laps. */
  async driveRun(practice = false) {
    const names = new Map((await this.drivers()).map(({ id, name }) => [id, name.split(' ')[0]]));
    const state = () => this.watch.snapshot?.state;
    for (;;) {
      await this.watch.until('the run to start', (s) => s.state === 'running');
      const seated = this.watch.snapshot?.track.lanes ?? [];
      const cars = seated.flatMap(({ driver }, lane) =>
        driver === null
          ? []
          : [{ lane, lapMs: paces[names.get(driver.id) ?? ''] ?? 200, wobbleMs: 20, gridMs: 20 }],
      );
      await drive(this.api, this.watch, cars, practice ? 2 : Number.MAX_SAFE_INTEGER, {
        halt: () => state() === 'between_runs',
      });
      if (practice) await command(this.api, { type: 'end' });
      await this.watch.until('the run to end', () => state() !== 'running');
      if (state() === 'over') break;
      await command(this.api, { type: 'start' });
    }
    await command(this.api, { type: 'back_to_setup' });
    await this.watch.until('setup', (s) => s.state === 'setup');
  }

  // --- The package

  /** The package of the series called `name`, also written to the work
   * folder as `file`. */
  async export(file: string, name = seriesName): Promise<Buffer> {
    const { series } = await this.series(name);
    const response = await this.api.post(`/api/series/${series.id}/package`);
    if (!response.ok()) fail(`exporting ${name}: ${response.status()} ${await response.text()}`);
    const bytes = await response.body();
    writeFileSync(join(workDir, `${file}.zip`), bytes);
    return bytes;
  }

  async upload(bytes: Buffer): Promise<Upload> {
    const response = await this.api.post('/api/series-packages', {
      headers: { 'Content-Type': 'application/zip' },
      data: bytes,
    });
    if (!response.ok()) fail(`uploading: ${response.status()} ${await response.text()}`);
    return (await response.json()) as Upload;
  }

  preview = (upload: Upload, choices: Choices = {}) =>
    this.post<Preview>(`/api/series-packages/${upload.id}/preview`, choices);

  import = (upload: Upload, { state }: Preview, choices: Choices = {}) =>
    this.post<Imported>(`/api/series-packages/${upload.id}/import`, { state, choices });

  /** Uploads, looks and imports, as race control clicks through it. */
  async takeOver(bytes: Buffer, choices: Choices = {}) {
    const upload = await this.upload(bytes);
    const preview = await this.preview(upload, choices);
    const done = await this.import(upload, preview, choices);
    return { upload, preview, done };
  }
}

interface Unknown {
  uuid: string;
  name: string;
  suggested: number | null;
  open: boolean;
  candidates: { id: number; name: string }[];
}
interface Upload {
  id: string;
  content: {
    series: { here: { id: number; name: string } | null };
    days: number;
    driven_days: number;
    results: number;
    drivers: Unknown[];
    cars: Unknown[];
    teams: Unknown[];
  };
}
interface Choices {
  drivers?: Record<string, number | null>;
  conflicts?: Record<string, 'here' | 'there'>;
  leave_out?: string[];
  take_deleted?: string[];
}
interface Imported {
  series: { id: number; name: string };
  counts: Record<string, Tally>;
  backup: string;
}

const driverInput = ({ name, short_name, spoken_name, birth_date, guest }: Driver) => {
  const [first_name, ...last] = name.split(' ');
  return { first_name, last_name: last.join(' '), short_name, spoken_name, birth_date, guest };
};

/** The code of the refusal of a request; fails if it is not refused. */
async function refusal(club: Club, path: string, body?: unknown): Promise<string> {
  const response = await club.api.post(path, { data: body });
  if (response.ok()) return `accepted (${response.status()})`;
  const { type } = (await response.json()) as { type: string };
  return `${response.status()} ${type.split('#')[1]}`;
}

// ---------------------------------------------------------------------------
// The clubs' own

const seriesName = 'Three Tracks Cup';
const trophyName = 'Team Trophy';

/** A's drivers; B knows Mia by the same name, Tom as Thomas, and another
 * Jonas Brandt. */
const driversOfA = [
  { first_name: 'Mia', last_name: 'Lindqvist', short_name: 'MLI', birth_date: '1990-04-12' },
  { first_name: 'Jonas', last_name: 'Brandt', short_name: 'JBR', birth_date: '1987-06-30' },
  { first_name: 'Elena', last_name: 'Ricci', short_name: 'ERI' },
  { first_name: 'Tom', last_name: 'Okafor', short_name: 'TOK', spoken_name: 'Tom' },
  { first_name: 'Sofia', last_name: 'Novak', short_name: 'SNO' },
  { first_name: 'Ben', last_name: 'Hartley', short_name: 'BHA', birth_date: '2009-11-02' },
];
const driversOfB = [
  { first_name: 'Mia', last_name: 'Lindqvist', short_name: 'MIA' },
  { first_name: 'Thomas', last_name: 'Okafor', short_name: 'THO' },
  { first_name: 'Jonas', last_name: 'Brandt', short_name: 'JON', birth_date: '1961-01-05' },
  { first_name: 'Greta', last_name: 'Vogel', short_name: 'GVO' },
];

const lanesOfA = ['#3b82f6', '#ef4444', '#22c55e', '#eab308'];
const lanesOfB = ['#a855f7', '#f97316', '#14b8a6'];
const lanesOfC = ['#ffffff', '#111827'];

const trackProfile = (name: string, colors: string[], length_cm: number) => ({
  ...fourLanes,
  name,
  lanes: colors.map((color, i) => ({
    name: `${name.split(' ')[0]} ${i + 1}`,
    color,
    length_cm: length_cm + i * 10,
    min_lap_s: 0.05,
  })),
});

const certificate = {
  event: 'Three Tracks Cup, day 1',
  location: 'Riverside',
  date: '8 January',
  signature: 'The chair',
};

/** Starts `club` with its administrator and its track with a logo. */
async function open(club: Club, track: ReturnType<typeof trackProfile>, logo: string) {
  await club.start();
  await setUpAdministrator(club.api, adminName, password);
  club.track = (await club.post<{ id: string }>('/api/tracks', track)).id;
  await club.putFile(`/api/tracks/${club.track}/logo`, 'image/svg+xml', picture(logo));
  await command(club.api, { type: 'select_track', id: club.track });
}

async function addDrivers(club: Club, drivers: Record<string, unknown>[]): Promise<number[]> {
  const ids: number[] = [];
  for (const driver of drivers) {
    ids.push((await club.post<{ id: number }>('/api/drivers', driver)).id);
  }
  return ids;
}

/** A race profile of short runs that begin at once. */
async function addRaceProfile(club: Club, name: string, meeting: unknown): Promise<string> {
  const races = await club.get<{ id: string; profile: Record<string, unknown> }[]>('/api/races');
  const { uuid: _uuid, ...base } =
    races.find(({ id }) => id === 'laps-10')?.profile ?? fail('No race profile to start from.');
  return (
    await club.post<{ id: string }>('/api/races', {
      ...base,
      name,
      mode: { kind: 'laps', laps: 3 },
      qualifying: { format: 'simultaneous', length: { kind: 'laps', laps: 2 } },
      meeting,
      start_lights: null,
      fuel: null,
    })
  ).id;
}

/** A's series, its first day not yet driven, and the series of its teams. */
async function seedA(club: Club) {
  await open(club, trackProfile('Riverside Raceway', lanesOfA, 1200), '#22c55e');
  const ids = await addDrivers(club, driversOfA);
  const cars: number[] = [];
  for (const car of someCars) cars.push((await club.post<{ id: number }>('/api/cars', car)).id);
  await club.putFile(`/api/drivers/${ids[0]}/photo`, 'image/svg+xml', picture('#0ea5e9'));
  await club.putFile(`/api/drivers/${ids[0]}/melody`, 'audio/wav', tone(440));
  await club.putFile(`/api/drivers/${ids[4]}/photo`, 'image/svg+xml', picture('#db2777'));
  await club.putFile(`/api/cars/${cars[1]}/photo`, 'image/svg+xml', picture('#f97316'));
  club.race = await addRaceProfile(club, 'Cup heats', {
    format: 'rotation',
    rotation: 'sequential',
  });

  const { id } = await club.post<{ id: number }>('/api/series', {
    name: seriesName,
    kind: 'drivers',
    scheme: { points: [10, 8, 6, 5, 4, 3], fastest_lap: 1, pole: 1 },
    drop_results: 1,
  });
  await club.put(`/api/series/${id}/entrants`, {
    entrants: ids.map((driver, i) => ({ driver, car: cars[i] ?? null })),
  });
  await club.put(`/api/series/${id}/plan`, {
    plan: ['practice', 'qualifying', 'race'].map((kind) => ({ kind, race_profile: club.race })),
  });
  await club.post('/api/evenings/plan', {
    series: id,
    evenings: [
      { name: 'Opening', date: '2027-01-08', track: club.track },
      { name: 'Second day', date: '2027-02-05' },
      { name: 'Third day' },
      { name: 'Final', date: '2027-04-02', track: club.track },
    ],
  });

  const teams: number[] = [];
  for (const [name, short_name, members] of [
    ['Night Owls', 'NOW', [ids[0], ids[1]]],
    ['Day Larks', 'DLA', [ids[2], ids[3]]],
  ]) {
    const team = await club.post<{ id: number }>('/api/teams', { name, short_name, members });
    teams.push(team.id);
  }
  await club.putFile(`/api/teams/${teams[0]}/melody`, 'audio/wav', tone(660));
  const sprint = await addRaceProfile(club, 'Team sprint', null);
  const trophy = await club.post<{ id: number }>('/api/series', {
    name: trophyName,
    kind: 'teams',
    scheme: { points: [3, 1] },
  });
  await club.put(`/api/series/${trophy.id}/entrants`, {
    entrants: [
      { driver: ids[0], car: cars[0], team: teams[0], co_drivers: [ids[1]] },
      { driver: ids[2], car: cars[2], team: teams[1], co_drivers: [ids[3]] },
    ],
  });
  await club.put(`/api/series/${trophy.id}/plan`, {
    plan: [{ kind: 'race', race_profile: sprint }],
  });
  await club.post('/api/evenings/plan', {
    series: trophy.id,
    evenings: [{ name: 'Team night', track: club.track }],
  });
}

/** B with drivers and a race of its own. */
async function seedB(club: Club) {
  await open(club, trackProfile('Hilltop Ring', lanesOfB, 900), '#7c3aed');
  const ids = await addDrivers(club, driversOfB);
  const car = (await club.post<{ id: number }>('/api/cars', someCars[0])).id;
  const race = await addRaceProfile(club, 'Hilltop sprint', null);
  await command(club.api, { type: 'select_kind', kind: 'race' });
  await command(club.api, { type: 'select_race', id: race });
  await command(club.api, {
    type: 'set_entrants',
    entrants: ids.slice(0, 3).map((driver, i) => ({ driver, car: i === 0 ? car : null })),
  });
  await command(club.api, { type: 'start' });
  await club.driveRun();
}

const seedC = (club: Club) => open(club, trackProfile('Harbour Slot', lanesOfC, 700), '#0f766e');

// ---------------------------------------------------------------------------
// What a club has

/** A result by what it is on every installation. */
const resultKey = ({ run, kind, heat }: ResultRow) =>
  heat === null ? `${kind} of ${run}` : `heat ${heat.number} (${heat.round}) of ${run}`;

/** The series as anyone sees it, everything by its name: the table, the
 * race days with their tracks, plans and results. `as` gives a driver
 * another name. */
async function seriesOf(club: Club, as: Record<string, string> = {}) {
  const [detail, drivers, cars, tracks, races, results] = await Promise.all([
    club.series(),
    club.drivers(),
    club.get<{ id: number; name: string }[]>('/api/cars'),
    club.get<{ id: string; profile: { name: string } }[]>('/api/tracks'),
    club.get<{ id: string; profile: { name: string } }[]>('/api/races'),
    club.results(),
  ]);
  const name = (driver: string) => as[driver] ?? driver;
  const named = <I>(list: { id: I; name: string }[], id: I | null | undefined) =>
    id == null ? null : (list.find((item) => item.id === id)?.name ?? `unknown ${String(id)}`);
  const profile = (list: { id: string; profile: { name: string } }[], id: string | null) =>
    named(
      list.map((item) => ({ id: item.id, name: item.profile.name })),
      id,
    );
  const entrants = (list: Entrant[]) =>
    list.map(({ driver, car }) => [name(named(drivers, driver) ?? ''), named(cars, car)]);
  const plan = (list: { kind: string; race_profile: string }[]) =>
    list.map(({ kind, race_profile }) => `${kind}: ${profile(races, race_profile)}`);
  const result = (id: number | null) => {
    const row = results.find((other) => other.id === id);
    return row === undefined ? null : resultKey(row);
  };
  const { id: _id, rounds, entrants: regulars, plan: planned, ...rules } = detail.series;
  const days = await Promise.all(
    rounds.map((round) => club.get<{ evening: Day }>(`/api/evenings/${round.evening}`)),
  );
  return {
    rules,
    entrants: entrants(regulars),
    plan: plan(planned),
    days: days.map(({ evening }, i) => ({
      name: evening.name,
      status: evening.status,
      date: evening.day.date,
      track: evening.day.foreign_track?.name ?? profile(tracks, evening.day.track),
      entrants: entrants(evening.day.entrants),
      plan: plan(evening.day.plan),
      started_at: evening.started_at,
      sections: evening.sections.map(({ kind, status, run, profile_name }) => ({
        kind,
        status,
        run,
        profile_name,
      })),
      race: result(rounds[i].race),
      qualifying: result(rounds[i].qualifying),
    })),
    table: detail.table.rows.map(({ place, total, competitor, cells }) => ({
      place,
      total,
      name: name(competitor.name),
      cells,
    })),
  };
}

/** A result as anyone sees it: without the ids of here. */
function resultAsSeen({ result, certificate }: SavedResult) {
  const plain = JSON.parse(
    JSON.stringify(result, (key, value: unknown) =>
      key === 'id' || key === 'driver_changes' || key === 'lap_drivers' ? undefined : value,
    ),
  ) as Record<string, unknown>;
  // The events name a driver by the id alone.
  delete plain.events;
  return { ...plain, certificate };
}

/** Everything of an installation that a package may change: the lists of
 * the API and the files beside the database, by their content. */
async function everything(club: Club): Promise<Record<string, unknown>> {
  const lists: Record<string, unknown> = {};
  for (const list of ['drivers', 'cars', 'teams', 'races', 'tracks', 'evenings', 'series']) {
    lists[list] = await club.get(`/api/${list}`);
  }
  const results = await club.results();
  lists.results = await Promise.all(results.map(({ id }) => club.get(`/api/results/${id}`)));
  const series = lists.series as { id: number }[];
  lists.tables = await Promise.all(series.map(({ id }) => club.get(`/api/series/${id}`)));
  // The versions in the addresses of photos and logos say when a file was
  // written.
  const known = JSON.parse(
    JSON.stringify(lists, (_key, value: unknown) =>
      typeof value === 'string' && value.startsWith('/api/') ? value.split('?')[0] : value,
    ),
  ) as Record<string, unknown>;
  known.files = filesOf(club);
  return known;
}

/** The files a package may write, each with the hash of its content. Not the
 * hidden temporary ones: every file the service writes begins as one, and a
 * kill in between leaves it there, unused. */
function filesOf(club: Club): Record<string, string> {
  const found: Record<string, string> = {};
  for (const folder of ['photos', 'melodies', 'races', 'tracks']) {
    let entries;
    try {
      entries = readdirSync(join(club.dataDir, folder), { recursive: true, withFileTypes: true });
    } catch {
      continue;
    }
    for (const entry of entries) {
      if (!entry.isFile() || /^\..*\.tmp$/.test(entry.name)) continue;
      const file = join(entry.parentPath, entry.name);
      const hash = createHash('sha256').update(readFileSync(file)).digest('hex').slice(0, 12);
      found[relative(club.dataDir, file).replaceAll('.', '_')] = hash;
    }
  }
  return found;
}

/** The laps of the driver `name` in the statistics. */
async function lapsOf(club: Club, name: string): Promise<number> {
  const { id } = await club.driver(name);
  const { figures } = await club.get<{ figures: { laps: number } }>(
    `/api/statistics/drivers/${id}`,
  );
  return figures.laps;
}

const records = (club: Club) => club.get<{ track: { name: string } }[]>('/api/records');

/** Holds the clubs against each other: the series as anyone sees it, every
 * result of it, and the packages they export now. */
async function same(see: Checks, a: Club, b: Club, file: string) {
  see.equal(`the series at ${b.name} as at ${a.name}`, await seriesOf(b), await seriesOf(a));
  const packages = [
    readPackage(await a.export(`${file}-${a.name}`)),
    readPackage(await b.export(`${file}-${b.name}`)),
  ];
  const [atA, atB] = sameForm(packages);
  see.equal(`the package of ${b.name} as that of ${a.name}`, atB, atA);
}

// ---------------------------------------------------------------------------
// The story

async function main() {
  const { keep } = parseArgs(process.argv.slice(2));
  const began = Date.now();
  const built = buildServer();
  // A copy, since another build may replace the binary while this runs;
  // beside it, where copying costs nothing on many file systems.
  const binaryDir = join(dirname(built), `series-test-${process.pid}`);
  mkdirSync(binaryDir);
  workDir = newDataDir('series-test');
  const cleanUp = () => {
    for (const server of running) server.kill('SIGKILL');
    running.clear();
    rmSync(binaryDir, { recursive: true, force: true });
    if (keep) console.log(`Kept ${workDir}`);
    else removeDataDir(workDir);
  };
  process.once('SIGINT', () => {
    cleanUp();
    process.exit(130);
  });
  try {
    binary = join(binaryDir, 'slotpilot-server');
    copyFileSync(built, binary, constants.COPYFILE_FICLONE);
    await story();
  } finally {
    cleanUp();
  }
  const took = Math.round((Date.now() - began) / 1000);
  console.log(
    `\nSeries test ${failed === 0 ? 'passed' : `FAILED: ${failed} steps`} after ${took} s.`,
  );
  if (failed > 0) process.exitCode = 1;
}

async function story() {
  const [a, b, c, late, partly, visitor] = ['a', 'b', 'c', 'newcomer', 'partly', 'visitor'].map(
    (name) => new Club(name),
  );
  await Promise.all([
    step('A, its club and its series', () => seedA(a)),
    step('B, its club with some of the drivers and a race', () => seedB(b)),
    step('C, a club with a track only', () => seedC(c)),
    step('three more clubs, for later', async () => {
      for (const club of [late, partly, visitor]) {
        await seedC(club);
        await club.stop();
      }
    }),
  ]);

  // 1.
  const first = await step('1. A drives day 1 and exports', async (see) => {
    await a.driveDay((await a.day('Opening')).id);
    const race = (await a.round('Opening')).race;
    see.ok('the race counts', race !== null);
    await a.put(`/api/results/${race}/certificate`, certificate);
    await a.driveDay((await a.day('Team night', trophyName)).id);
    const bytes = await a.export('a1');
    const { document } = readPackage(bytes);
    see.equal('what is in it', counted(document), {
      days: 4,
      drivers: 6,
      cars: 4,
      teams: 0,
      results: (await a.resultsOf('Opening')).length,
      tracks: ['Riverside Raceway'],
    });
    return bytes;
  });
  // The two conflicts to come: Ben is changed at A first, Sofia at B.
  await a.changeDriver('Ben Hartley', { short_name: 'BAA' });
  await sleep(1100);

  // 2.
  await step('2. B imports it', (see) => importAtB(see, a, b, made(first, 'the package of A')));
  await step('2. B has the results of day 1', (see) => dayOneAt(see, a, b));
  const second = await step('2. B drives day 2 with a guest, corrects and exports', (see) =>
    dayTwo(see, b),
  );

  // 3.
  const third = await step('3. C imports it, drives day 3 and exports', (see) =>
    dayThree(see, b, c, made(second, 'the package of B')),
  );

  // 4.
  await sleep(1100);
  await step('4. A changes things meanwhile', (see) => meanwhile(see, a));
  const answers = await step('4. copies of A', () => a.copies('a-here', 'a-there'));
  await Promise.all(
    (['here', 'there'] as const).map((side, i) =>
      step(`4. A imports the package of C, every conflict as it is ${side}`, (see) =>
        answered(see, made(answers, 'the copies')[i], side, made(third, 'the package of C')),
      ),
    ),
  );
  await step('4. A imports the package of C as suggested', (see) =>
    importAtA(see, a, c, made(third, 'the package of C')),
  );

  // 5.
  const fourth = await step('5. A corrects a heat of B and exports again', async () => {
    // One Thomas of B drove in: whose it is matters in step 7.
    const heat = (await a.resultsOf('Second day')).find(
      ({ result }) =>
        result.kind === 'heat' && result.entries.some(({ driver }) => isOkafor(driver)),
    );
    const entry = heat?.result.entries[0];
    await a.post(`/api/results/${heat?.id}/penalties`, {
      lane: entry?.lane,
      driver: entry?.driver?.id,
      name: 'Pushed',
      penalty: { kind: 'laps', laps: 1 },
    });
    return a.export('a2');
  });
  const before = await step('5. copies of B', () => b.copies('b-outdated', 'b-killed', 'b-new'));
  await Promise.all(
    [b, c].map((club) =>
      step(`5. ${club.name.toUpperCase()} imports it without a question`, (see) =>
        takeOverUnasked(see, club, made(fourth, 'the second package of A')),
      ),
    ),
  );
  await step('5. A and B have the same', (see) => same(see, a, b, 'same-b'));
  await step('5. A and C have the same', (see) => same(see, a, c, 'same-c'));
  await step('5. every overall result is that of its heats', async (see) => {
    for (const club of [a, b, c]) {
      for (const day of ['Opening', 'Second day', 'Third day']) await addsUp(see, club, day);
    }
  });
  await step('5. statistics count every track, records the own only', async (see) => {
    for (const [club, track] of [
      [a, 'Riverside Raceway'],
      [b, 'Hilltop Ring'],
      [c, 'Harbour Slot'],
    ] as const) {
      for (const name of ['Sofia Novak', 'Ben Hartley', 'Kim']) {
        see.equal(
          `${name} at ${club.name}`,
          await lapsOf(club, name),
          await lapsInSeries(club, name),
        );
      }
      const tracks = (await records(club)).map((record) => record.track.name);
      see.equal(`the records of ${club.name}`, tracks, [track]);
    }
  });

  // 6 and 7, each on copies of its own.
  const [ofA, ofB] = await Promise.all([
    step('6. copies of A', () =>
      a.copies('a-late', 'a-crossing', 'a-teams', 'a-profile', 'a-closed', 'a-new'),
    ),
    step('6. copies of B', () =>
      b.copies(
        'b-crossing',
        'b-busy',
        'b-teams',
        'b-deleted',
        'b-file',
        'b-apart',
        'b-profile',
        'b-closed',
      ),
    ),
  ]);
  const [aLate, aCrossing, aTeams, aProfile, aClosed, aNew] = ofA ?? [];
  const [bCrossing, bBusy, bTeams, bDeleted, bFile, bApart, bProfile, bClosed] = ofB ?? [];
  const [bOutdated, bKilled, bNew] = before ?? [];
  await Promise.all([a.stop(), b.stop()]);
  const newest = () => made(fourth, 'the second package of A');
  await Promise.all([
    step('6. older packages come late, and the same one twice', (see) =>
      lateAndTwice(see, aLate, [
        made(second, 'the package of B'),
        made(third, 'the package of C'),
        newest(),
      ]),
    ),
    step('6. two packages cross', (see) => crossing(see, aCrossing, bCrossing)).then(() =>
      step('6. a race deleted elsewhere, then where it was driven', (see) =>
        raceDeleted(see, aCrossing, bCrossing),
      ),
    ),
    step('6. refused while a race day of the series is under way', (see) =>
      busy(see, bBusy, newest()),
    ),
    step('6. something changes between preview and import', (see) =>
      outdated(see, bOutdated, newest()),
    ),
    step('6. a race day left out, then taken after all', (see) =>
      leftOut(see, partly, c, newest()),
    ),
    step('7. a team renamed', (see) => teams(see, aTeams, bTeams)),
    step('7. a driver deleted here comes back only if wanted', (see) =>
      deleted(see, bDeleted, newest()),
    ),
    step('7. a match taken back is asked about again', (see) =>
      apart(see, bApart, made(first, 'the package of A'), newest()),
    ),
    step('7. a match taken back, then somebody new', (see) =>
      apartAsNew(see, bNew, aNew, newest()),
    ),
    step('7. drivers imported from a file in between', (see) => driversFile(see, bFile, newest())),
    step('7. a race profile changed on both sides', (see) => ownProfiles(see, aProfile, bProfile)),
    step('7. a closed series', (see) => closedSeries(see, aClosed, bClosed, visitor)),
  ]);
  await c.stop();
  await step('6. killed while importing a new series', (see) => killed(see, late, newest()));
  await step('6. killed while importing into the series there', (see) =>
    killed(see, bKilled, newest()),
  );
}

/** How much of what a package has. */
const counted = (document: ReturnType<typeof readPackage>['document']) => ({
  days: document.days.length,
  drivers: document.drivers.length,
  cars: document.cars.length,
  teams: document.teams.length,
  results: document.results.length,
  tracks: document.tracks.map(({ name }) => name).sort(),
});

async function importAtB(see: Checks, a: Club, b: Club, bytes: Buffer) {
  const own = {
    drivers: await b.drivers(),
    records: await records(b),
    laps: await lapsOf(b, 'Mia Lindqvist'),
  };
  const pack = readPackage(bytes);
  const upload = await b.upload(bytes);
  const { content } = upload;
  const ofB = (name: string) => own.drivers.find((driver) => driver.name === name)?.id;
  see.equal('the series is new', content.series.here, null);
  see.equal(
    'who is suggested',
    Object.fromEntries(
      content.drivers.map(({ name, suggested, open }) => [name, [suggested, open]]),
    ),
    {
      'Mia Lindqvist': [ofB('Mia Lindqvist'), false],
      // Born in another year.
      'Jonas Brandt': [null, false],
      'Elena Ricci': [null, false],
      'Tom Okafor': [null, false],
      'Sofia Novak': [null, false],
      'Ben Hartley': [null, false],
    },
  );
  see.equal(
    'the car of the same name is suggested',
    content.cars.filter(({ suggested }) => suggested !== null).map(({ name }) => name),
    ['Blue Arrow'],
  );
  const mia = uuidOf(pack, 'drivers', 'Mia Lindqvist');
  const tom = uuidOf(pack, 'drivers', 'Tom Okafor');
  const choices: Choices = {
    drivers: { [tom]: ofB('Thomas Okafor') ?? null },
    conflicts: { [mia]: 'there', [tom]: 'here' },
  };
  const twice = { [tom]: ofB('Thomas Okafor'), [mia]: ofB('Thomas Okafor') };
  see.equal(
    'two of the package cannot be the same here',
    await refusal(b, `/api/series-packages/${upload.id}/preview`, { drivers: twice }),
    '400 invalid_series_package_choice',
  );
  const before = await everything(b);
  const preview = await b.preview(upload, choices);
  see.equal('a preview changes nothing', await everything(b), before);
  see.equal('its days are new', statuses(preview, 'days'), { new: 4 });
  see.equal('its results are new', statuses(preview, 'results'), { new: content.results });
  see.equal('who was matched is asked about', withStatus(preview, 'conflict'), [
    'drivers: Mia Lindqvist',
    'drivers: Tom Okafor',
  ]);
  const done = await b.import(upload, preview, choices);
  see.equal('it did what the preview said', done.counts, preview.counts);
  see.ok('a backup was made', done.backup !== '');

  const drivers = await b.drivers();
  see.equal(
    'its drivers now',
    drivers.map(({ name, birth_date }) => `${name} ${birth_date ?? ''}`.trim()).sort(),
    [
      'Ben Hartley 2009-11-02',
      'Elena Ricci',
      'Greta Vogel',
      'Jonas Brandt 1961-01-05',
      'Jonas Brandt 1987-06-30',
      'Mia Lindqvist 1990-04-12',
      'Sofia Novak',
      'Thomas Okafor',
    ],
  );
  const [miaA, miaB] = [await a.driver('Mia Lindqvist'), await b.driver('Mia Lindqvist')];
  see.equal('Mia is still who she was', miaB.id, ofB('Mia Lindqvist'));
  for (const file of ['photo', 'melody'] as const) {
    const [there, here] = [await a.bytes(miaA[file]), await b.bytes(miaB[file])];
    see.ok(`her ${file} came along`, there !== null && here !== null && there.equals(here));
  }
  see.equal('the records of B', await records(b), own.records);
  see.equal(
    'the laps of Mia: those of both',
    await lapsOf(b, 'Mia Lindqvist'),
    own.laps + (await lapsInSeries(a, 'Mia Lindqvist')),
  );
}

/** The laps of the driver `name` in the runs of the series at `club`. */
async function lapsInSeries(club: Club, name: string): Promise<number> {
  let laps = 0;
  for (const { name: day } of (await club.series()).series.rounds) {
    for (const { result } of await club.resultsOf(day)) {
      if (result.kind === 'meeting') continue;
      for (const entry of result.entries) if (entry.driver?.name === name) laps += entry.laps;
    }
  }
  return laps;
}

/** Whether `club` serves `wanted` at `path`. */
async function sameFile(
  see: Checks,
  what: string,
  club: Club,
  path: string | null,
  wanted: Buffer | null,
) {
  const found = await club.bytes(path);
  see.ok(
    what,
    wanted !== null && found !== null && wanted.equals(found),
    path === null ? 'there is none' : `${path} is ${found === null ? 'not there' : 'another'}`,
  );
}

/** Where the logo of the track of the race day called `name` is served. */
async function dayLogo(club: Club, name: string): Promise<string | null> {
  const { evening } = await club.round(name);
  return (await club.get<{ track_logo: string | null }>(`/api/evenings/${evening}`)).track_logo;
}

const logoOf = async (club: Club, day: string) => club.bytes(await dayLogo(club, day));
const has = (picture: Buffer | null, color: string) => picture?.includes(color) ?? false;

/** Day 1, driven at `a`, as `b` has it now. */
async function dayOneAt(see: Checks, a: Club, b: Club) {
  see.equal(
    'the series as at A',
    await seriesOf(b, { 'Thomas Okafor': 'Tom Okafor' }),
    await seriesOf(a),
  );
  const [there, here] = [await a.resultsOf('Opening'), await b.resultsOf('Opening')];
  see.equal('its results', here.map(resultAsSeen), there.map(resultAsSeen));
  const logo = await a.bytes(`/api/tracks/${a.track}/logo`);
  for (const result of here) {
    const { track } = result.result;
    const label = `result ${result.id}`;
    see.equal(`${label}: the track of A`, track.name, 'Riverside Raceway');
    see.equal(`${label}: is no track of B`, result.own_track, null);
    see.equal(`${label}: does not count for the records`, result.counts_for_records, false);
    const { snapshot } = await b.get<{
      snapshot: { track: { name: string; logo: string | null; lanes: { color: string }[] } };
    }>(`/api/results/${result.id}/replay`);
    see.equal(
      `${label}: the lanes of its replay`,
      snapshot.track.lanes.map(({ color }) => color),
      lanesOfA,
    );
    await sameFile(see, `${label}: the logo of its track`, b, result.track_logo, logo);
    await sameFile(see, `${label}: the logo of its replay`, b, snapshot.track.logo, logo);
    for (const file of ['export.csv', 'timing.csv', 'events.csv', 'export.json']) {
      see.ok(`${label}: ${file}`, (await b.bytes(`/api/results/${result.id}/${file}`)) !== null);
    }
  }
  await sameFile(see, 'the logo of the race day', b, await dayLogo(b, 'Opening'), logo);
  const race = here.find(({ result }) => result.kind === 'meeting');
  see.equal('the texts of the certificate', race?.certificate, certificate);
}

/** The guest Kim signs up with a new car, which is then the one Kim usually
 * drives, and is let in. */
async function signUpKim(club: Club): Promise<Entrant> {
  const { key } = await club.post<{ key: string }>('/api/signups/open', { hours: 1 });
  const response = await club.api.post(`/api/signup?key=${encodeURIComponent(key)}`, {
    multipart: {
      data: JSON.stringify({
        first_name: 'Kim',
        car: { kind: 'new', maker: 'Rapido', model: 'Rally 90' },
      }),
    },
  });
  if (!response.ok()) fail(`signing up: ${response.status()} ${await response.text()}`);
  const { signups } = await club.get<{ signups: { id: number }[] }>('/api/signups');
  await club.post(`/api/signups/${signups[0].id}/decide`, { action: 'accept' });
  await club.changeDriver('Kim', { guest: true });
  const { id, preferred_car } = await club.driver('Kim');
  return { driver: id, car: preferred_car };
}

/** The name of the car the driver `name` usually drives. */
async function usualCar(club: Club, name: string): Promise<string | undefined> {
  const { preferred_car } = await club.driver(name);
  const cars = await club.get<{ id: number; name: string }[]>('/api/cars');
  return cars.find(({ id }) => id === preferred_car)?.name;
}

/** B drives the day without a track on its own, with a guest and without
 * Ben. */
async function dayTwo(see: Checks, b: Club): Promise<Buffer> {
  const day = await b.day('Second day');
  const kim = await signUpKim(b);
  const ben = (await b.driver('Ben Hartley')).id;
  const { entrants } = (await b.series()).series;
  await b.driveDay(day.id, {
    track: b.track,
    entrants: [...entrants.filter(({ driver }) => driver !== ben), kim],
  });
  const driven = await b.day('Second day');
  see.equal('it is done', driven.status, 'done');
  const table = (await b.series()).table.rows;
  see.ok(
    'the guest is in the table',
    table.some(({ competitor }) => competitor.name === 'Kim'),
  );
  const heat = (await b.resultsOf('Second day')).find(({ result }) => result.kind === 'heat');
  const entry = heat?.result.entries[0];
  const corrected = await b.post<SavedResult>(`/api/results/${heat?.id}/corrections`, {
    lane: entry?.lane,
    driver: entry?.driver?.id,
    correction: { kind: 'adjust_laps', laps: -1 },
  });
  see.equal('the correction is there', corrected.result.corrections?.length, 1);
  see.equal('the overall result follows', corrected.overall?.worked_out, true);
  await addsUp(see, b, 'Second day');
  await b.changeDriver('Ben Hartley', { short_name: 'BBB' });
  await b.changeDriver('Sofia Novak', { short_name: 'SBB' });
  return b.export('b1');
}

async function dayThree(see: Checks, b: Club, c: Club, bytes: Buffer): Promise<Buffer> {
  const { preview, done } = await c.takeOver(bytes);
  see.equal(
    'all of it is new',
    changing(preview).filter((item) => !item.endsWith('(new)')),
    [],
  );
  see.equal('it did what the preview said', done.counts, preview.counts);
  see.equal('the series as at B', await seriesOf(c), await seriesOf(b));
  see.equal('no records yet', await records(c), []);
  // A's came by way of B.
  for (const [day, logo] of [
    ['Opening', '#22c55e'],
    ['Second day', '#7c3aed'],
  ]) {
    const there = await logoOf(b, day);
    see.ok(`the logo of the ${day.toLowerCase()} at B is a picture of ${logo}`, has(there, logo));
    await sameFile(see, `the logo of the ${day.toLowerCase()}`, c, await dayLogo(c, day), there);
  }
  await c.driveDay((await c.day('Third day')).id, { track: c.track });
  const tracks = (await seriesOf(c)).days.map(({ track }) => track);
  see.equal('the tracks of the days', tracks, [
    'Riverside Raceway',
    'Hilltop Ring',
    'Riverside Raceway',
    'Harbour Slot',
  ]);
  see.equal(
    'records of its own track only',
    (await records(c)).map(({ track }) => track.name),
    ['Harbour Slot'],
  );
  return c.export('c1');
}

/** What A changes while the series is away. */
async function meanwhile(see: Checks, a: Club) {
  const final = await a.day('Final');
  await a.put(`/api/evenings/${final.id}`, {
    name: final.name,
    date: '2027-04-16',
    track: a.track,
  });
  await a.changeDriver('Elena Ricci', { short_name: 'ELR' });
  await a.changeDriver('Sofia Novak', { short_name: 'SAA' });
  const heat = (await a.resultsOf('Opening')).find(({ result }) => result.kind === 'heat');
  const entry = heat?.result.entries[0];
  await a.post(`/api/results/${heat?.id}/penalties`, {
    lane: entry?.lane,
    driver: entry?.driver?.id,
    name: 'Cut the corner',
    penalty: { kind: 'laps', laps: 1 },
  });
  // The overall result follows, and the table with it.
  await addsUp(see, a, 'Opening');
}

/** Whether everyone has the laps of all their heats in the overall result of
 * the race of a day. */
async function addsUp(see: Checks, club: Club, day: string) {
  const results = await club.resultsOf(day);
  const lapsOfDrivers = (kind: string) => {
    const laps: Record<string, number> = {};
    for (const { result } of results.filter(({ result }) => result.kind === kind)) {
      for (const { driver, laps: driven } of result.entries) {
        const name = driver?.name ?? '';
        laps[name] = (laps[name] ?? 0) + driven;
      }
    }
    return Object.entries(laps).sort();
  };
  see.equal(
    `the overall result of the ${day.toLowerCase()} at ${club.name} is that of its heats`,
    lapsOfDrivers('meeting'),
    lapsOfDrivers('heat'),
  );
}

const conflicts = ['drivers: Ben Hartley', 'drivers: Sofia Novak'];

/** A copy of A takes the package with `side` for each conflict. */
async function answered(see: Checks, club: Club, side: 'here' | 'there', bytes: Buffer) {
  await club.restart();
  const pack = readPackage(bytes);
  const choices: Choices = {
    conflicts: Object.fromEntries(
      ['Ben Hartley', 'Sofia Novak'].map((name) => [uuidOf(pack, 'drivers', name), side]),
    ),
  };
  const { preview } = await club.takeOver(bytes, choices);
  see.equal('the conflicts', withStatus(preview, 'conflict'), conflicts);
  see.equal(
    'who they are now',
    await shortNames(club, 'Ben Hartley', 'Sofia Novak'),
    side === 'here' ? ['BAA', 'SAA'] : ['BBB', 'SBB'],
  );
  await club.stop();
}

const shortNames = (club: Club, ...drivers: string[]) =>
  Promise.all(drivers.map(async (name) => (await club.driver(name)).short_name));

/** The series comes home: what A drove and changed stays, the days driven
 * elsewhere are there. */
async function importAtA(see: Checks, a: Club, c: Club, bytes: Buffer) {
  const own = {
    records: await records(a),
    results: await a.results(),
    opening: await a.resultsOf('Opening'),
    final: await a.day('Final'),
  };
  const upload = await a.upload(bytes);
  see.equal('nobody is unknown but the guest', names(upload.content.drivers), ['Kim']);
  see.equal("no car but the guest's", names(upload.content.cars), [await usualCar(c, 'Kim')]);
  see.equal('no team is unknown', upload.content.teams, []);
  see.equal('the series is known', upload.content.series.here?.name, seriesName);
  const preview = await a.preview(upload);
  see.equal('the conflicts', withStatus(preview, 'conflict'), conflicts);
  see.equal(
    'the later change is preselected',
    preview.drivers
      .filter(({ conflict }) => conflict !== undefined)
      .map(({ name, conflict }) => [name, conflict?.preselected, conflict?.side])
      .sort(),
    [
      ['Ben Hartley', 'there', 'there'],
      ['Sofia Novak', 'here', 'here'],
    ],
  );
  const kept = withStatus(preview, 'kept');
  see.ok('A keeps the day it moved', kept.includes('days: Final'), kept.join(', '));
  see.ok('A keeps the name it changed', kept.includes('drivers: Elena Ricci'), kept.join(', '));
  const elsewhere = (await c.results()).length - own.opening.length;
  see.equal(
    'the results of A are known, the others new',
    [statuses(preview, 'results').new, itemsOf(preview, 'results').length],
    [elsewhere, elsewhere + own.opening.length],
  );
  see.equal(
    'only what got a penalty at A differs',
    itemsOf(preview, 'results')
      .filter(({ status }) => status !== 'new' && status !== 'unchanged')
      .map(({ status, reason }) => `${status} ${reason ?? ''}`),
    // The heat. Its overall result only follows from it.
    ['kept newer_here'],
  );
  await a.import(upload, preview);

  const results = await a.results();
  see.equal('nothing is there twice', results.length, own.results.length + elsewhere);
  see.equal('the results of A are as they were', await a.resultsOf('Opening'), own.opening);
  see.equal('its records are as they were', await records(a), own.records);
  see.equal('the day A moved', (await a.day('Final')).day, own.final.day);
  see.equal('the guest', (await a.driver('Kim')).guest, true);
  see.equal('the car of the guest', await usualCar(a, 'Kim'), await usualCar(c, 'Kim'));
  see.equal(
    'the days and their tracks',
    (await seriesOf(a)).days.map(({ name, status, track }) => [name, status, track]),
    [
      ['Opening', 'done', 'Riverside Raceway'],
      ['Second day', 'done', 'Hilltop Ring'],
      ['Final', 'planned', 'Riverside Raceway'],
      ['Third day', 'done', 'Harbour Slot'],
    ],
  );
  see.equal('short names', await shortNames(a, 'Ben Hartley', 'Sofia Novak', 'Elena Ricci'), [
    'BBB',
    'SAA',
    'ELR',
  ]);
  for (const day of ['Second day', 'Third day']) {
    const [here, there] = [await a.resultsOf(day), await c.resultsOf(day)];
    see.equal(
      `the results of the ${day.toLowerCase()}`,
      here.map(resultAsSeen),
      there.map(resultAsSeen),
    );
  }
}

/** Tom at A, Thomas at B. */
const isOkafor = (driver: { name: string } | null) => driver?.name.endsWith('Okafor') ?? false;

const names = (items: { name: string }[]) => items.map(({ name }) => name).sort();

/** Takes a package over that must ask nothing. */
async function takeOverUnasked(see: Checks, club: Club, bytes: Buffer): Promise<Preview> {
  const { upload, preview, done } = await club.takeOver(bytes);
  const { drivers, cars, teams } = upload.content;
  see.equal(
    'nobody has to be matched',
    names([...drivers, ...cars, ...teams].filter(({ open }) => open)),
    [],
  );
  see.equal('no conflict', withStatus(preview, 'conflict'), []);
  see.equal('it did what the preview said', done.counts, preview.counts);
  return preview;
}

/** Packages that hold nothing new change nothing. */
async function lateAndTwice(see: Checks, club: Club, packages: Buffer[]) {
  await club.restart();
  const before = await everything(club);
  for (const [i, bytes] of [...packages, packages[0]].entries()) {
    const preview = await takeOverUnasked(see, club, bytes);
    see.equal(`package ${i + 1} changes nothing, says the preview`, changing(preview), []);
    see.equal(`package ${i + 1} changed nothing`, await everything(club), before);
  }
  await club.stop();
}

/** Each of two clubs changes something and exports before it has the
 * package of the other. */
async function crossing(see: Checks, a: Club, b: Club) {
  await Promise.all([a.restart(), b.restart()]);
  await a.changeDriver('Ben Hartley', { short_name: 'BXA' });
  await b.changeDriver('Elena Ricci', { short_name: 'EXB' });
  // A corrects one heat B drove and B another, which both change the overall
  // result of the race.
  const [ofB, another] = (await a.resultsOf('Second day')).filter(
    ({ result }) => result.kind === 'heat',
  );
  await a.post(`/api/results/${ofB.id}/penalties`, {
    lane: ofB.result.entries[0].lane,
    driver: ofB.result.entries[0].driver?.id,
    penalty: { kind: 'laps', laps: 1 },
  });
  const other = (await b.resultsOf('Second day')).filter(({ result }) => result.kind === 'heat')[1];
  await b.post(`/api/results/${other.id}/penalties`, {
    lane: other.result.entries[0].lane,
    driver: other.result.entries[0].driver?.id,
    penalty: { kind: 'laps', laps: 1 },
  });
  // They may be the heats corrected before.
  const penaltiesOfB = (another.result.penalties?.length ?? 0) + 1;
  const penalties = (ofB.result.penalties?.length ?? 0) + 1;
  const { evening } = await b.round('Final');
  await b.put(`/api/evenings/${evening}`, { name: 'Grand final', date: '2027-05-07' });
  const [fromA, fromB] = [await a.export('crossing-a'), await b.export('crossing-b')];
  await takeOverUnasked(see, a, fromB);
  await takeOverUnasked(see, b, fromA);
  see.equal(
    'both changes are there',
    [...(await shortNames(a, 'Elena Ricci')), ...(await shortNames(b, 'Ben Hartley'))],
    ['EXB', 'BXA'],
  );
  const back = (await b.resultsOf('Second day')).filter(({ result }) => result.kind === 'heat');
  see.equal('the penalty of A is at B', back[0].result.penalties?.length, penalties);
  const there = (await a.resultsOf('Second day')).filter(({ result }) => result.kind === 'heat');
  see.equal('the penalty of B is at A', there[1].result.penalties?.length, penaltiesOfB);
  await Promise.all([addsUp(see, a, 'Second day'), addsUp(see, b, 'Second day')]);
  see.equal(
    'the result is still one of B',
    [back[0].own_track, back[0].imported, back[0].counts_for_records],
    [b.track, false, true],
  );
  await same(see, a, b, 'crossed');
  for (const [club, other] of [
    [a, b],
    [b, a],
  ]) {
    const preview = await takeOverUnasked(see, club, await other.export(`crossed-${other.name}`));
    see.equal(
      `${other.name} has nothing new for ${club.name}`,
      itemsOf(preview, 'results').filter(({ status }) => status !== 'unchanged'),
      [],
    );
  }
  await Promise.all([a.stop(), b.stop()]);
}

/** B deletes the race A drove, which goes on counting at A. Then each deletes
 * the race B drove: that goes from the table of A too. */
async function raceDeleted(see: Checks, a: Club, b: Club) {
  await Promise.all([a.restart(), b.restart()]);
  const table = async (club: Club) => (await seriesOf(club)).table;
  const drop = async (club: Club, day: string) =>
    call(club.api, 'DELETE', `/api/results/${(await club.round(day)).race}`);
  const full = await table(a);
  await drop(b, 'Opening');
  const less = await table(b);
  see.ok('the points are gone at B', differences(full, less).length > 0);
  for (const turn of [1, 2]) {
    const preview = await takeOverUnasked(see, a, await b.export(`race-deleted-b${turn}`));
    see.equal(
      `A is told, time ${turn}`,
      [preview.days.find(({ name }) => name === 'Opening')?.reason, preview.notes],
      ['deleted_there', [{ what: 'still_count', count: 1 }]],
    );
    see.equal(`nothing changes at A, time ${turn}`, changing(preview), []);
    see.equal(`the table of A stays, time ${turn}`, await table(a), full);
    await takeOverUnasked(see, b, await a.export(`race-deleted-a${turn}`));
    see.equal(`the table of B stays, time ${turn}`, await table(b), less);
  }
  await drop(b, 'Second day');
  await takeOverUnasked(see, a, await b.export('race-deleted-own'));
  see.equal('what B drove and deleted counts nowhere', (await a.round('Second day')).race, null);
  see.ok('what A drove still counts there', (await a.round('Opening')).race !== null);
  await Promise.all([a.stop(), b.stop()]);
}

async function busy(see: Checks, club: Club, bytes: Buffer) {
  await club.restart();
  const upload = await club.upload(bytes);
  const { state } = await club.preview(upload);
  const { id } = (await club.series()).series;
  const { evening } = await club.round('Final');
  await club.post(`/api/evenings/${evening}/begin`, { track: club.track });
  const before = await everything(club);
  const asked = async () => [
    await refusal(club, `/api/series/${id}/package`),
    await refusal(club, `/api/series-packages/${upload.id}/preview`, {}),
    await refusal(club, `/api/series-packages/${upload.id}/import`, { state }),
  ];
  see.equal('between its runs', await asked(), Array(3).fill('409 series_under_way'));
  await command(club.api, { type: 'start' });
  await club.watch.until('the run to start', (s) => s.state === 'running');
  see.equal('during a run', await asked(), [
    '409 series_under_way',
    '409 not_in_setup',
    '409 not_in_setup',
  ]);
  await command(club.api, { type: 'discard' });
  await club.watch.until('setup', (s) => s.state === 'setup');
  see.equal('nothing changed', await everything(club), before);
  await club.stop();
}

/** What was looked at is what is imported, or nothing. */
async function outdated(see: Checks, club: Club, bytes: Buffer) {
  await club.restart();
  const upload = await club.upload(bytes);
  const order = `/api/series-packages/${upload.id}/import`;
  const old = await club.preview(upload);
  see.equal(
    'other choices than in the preview',
    await refusal(club, order, {
      state: old.state,
      choices: { leave_out: [itemsOf(old, 'days')[0].uuid] },
    }),
    '409 series_package_outdated',
  );
  const jonas = await club.driver('Jonas Brandt', '1987');
  await club.put(`/api/drivers/${jonas.id}`, { ...driverInput(jonas), short_name: 'JXX' });
  see.equal(
    'a driver changed',
    await refusal(club, order, { state: old.state }),
    '409 series_package_outdated',
  );
  const { state } = await club.preview(upload);
  await command(club.api, { type: 'select_kind', kind: 'practice' });
  await command(club.api, { type: 'start' });
  await club.watch.until('the run to start', (s) => s.state === 'running');
  see.equal('a run started', await refusal(club, order, { state }), '409 not_in_setup');
  await club.driveRun(true);
  const before = await everything(club);
  const again = await club.preview(upload);
  see.equal('all of this changed nothing', await everything(club), before);
  await club.import(upload, again);
  see.equal('after another look it is imported', (await club.day('Third day')).status, 'done');
  await club.stop();
}

/** A club takes the package without a day first, then all of it. */
async function leftOut(see: Checks, club: Club, c: Club, bytes: Buffer) {
  await club.restart();
  const day = uuidOf(readPackage(bytes), 'days', 'Second day');
  await club.takeOver(bytes, { leave_out: [day] });
  const days = async (of: Club) => (await seriesOf(of)).days.map(({ name }) => name);
  see.equal('the days', await days(club), ['Opening', 'Final', 'Third day']);
  see.equal(
    'the results: those of the days taken',
    (await club.results()).length,
    (await c.results()).length - (await c.resultsOf('Second day')).length,
  );
  await takeOverUnasked(see, club, bytes);
  see.equal('the days, all of them', await days(club), await days(c));
  await same(see, c, club, 'left-out');
  await club.stop();
}

/** Kills the service at several moments of an import: afterwards all of it
 * is there or nothing, and the next import brings all of it. */
async function killed(see: Checks, club: Club, bytes: Buffer) {
  const copy = (name: string) => {
    const twin = new Club(`${club.name}-${name}`);
    cpSync(club.dataDir, twin.dataDir, { recursive: true, preserveTimestamps: true });
    return twin;
  };
  const whole = copy('whole');
  await whole.restart();
  const nothing = await everything(whole);
  const upload = await whole.upload(bytes);
  const preview = await whole.preview(upload);
  const began = performance.now();
  await whole.import(upload, preview);
  const took = performance.now() - began;
  const all = await everything(whole);
  await whole.stop();

  const ended: string[] = [];
  /** Kills one after `part` of the time; whether all of it was there. */
  const one = async (part: number, name: string): Promise<boolean> => {
    const after = Math.round(took * part);
    const victim = copy(name);
    await victim.restart();
    const pending = await victim.upload(bytes);
    const seen = await victim.preview(pending);
    let answered = false;
    const importing = victim.import(pending, seen).then(
      () => (answered = true),
      () => false,
    );
    await sleep(after);
    const saidDone = answered;
    await victim.stop(true);
    await importing;
    await victim.restart();
    const found = await everything(victim);
    const [fromNothing, fromAll] = [differences(nothing, found), differences(all, found)];
    const is = fromAll.length === 0 ? 'all' : fromNothing.length === 0 ? 'nothing' : 'a part';
    ended.push(`${after} ms ${is}`);
    see.ok(
      `killed after ${after} ms, all or nothing is there`,
      is !== 'a part',
      `against nothing: ${few(fromNothing, 3)}; against all: ${few(fromAll, 3)}`,
    );
    see.ok(`killed after ${after} ms, what was answered is there`, !saidDone || is === 'all');
    await takeOverUnasked(see, victim, bytes);
    see.equal(`killed after ${after} ms, then imported again`, await everything(victim), all);
    await victim.stop();
    see.equal(`killed after ${after} ms, nothing left over`, topFolder(victim), topFolder(whole));
    return is === 'all';
  };
  // Three at a time, each beginning at another moment and then going where
  // it turns from nothing to all, which is where a part would be left.
  await Promise.all(
    [0.3, 0.7, 1].map(async (first, row) => {
      let part = first;
      for (const [i, next] of [0.2, 0.1, 0.05, 0.03].entries()) {
        part += (await one(part, `killed-${row + 1}-${i + 1}`)) ? -next : next;
      }
    }),
  );
  see.notes.push(`an import takes ${Math.round(took)} ms; killed after ${ended.join(', ')}`);
}

/** The files and folders of an installation, but for the database's own and
 * the hidden one of a backup broken off, which goes at a start ten minutes
 * later. */
const topFolder = (club: Club) =>
  readdirSync(club.dataDir)
    .filter((name) => !/\.db-(wal|shm)$|^\.backup-/.test(name))
    .sort();

async function teams(see: Checks, a: Club, b: Club) {
  await Promise.all([a.restart(), b.restart()]);
  const { preview } = await b.takeOver(await a.export('teams-1', trophyName));
  see.equal('its teams are new', statuses(preview, 'teams'), { new: 2 });
  const teamsOf = async (club: Club) =>
    (await club.get<{ name: string; members: number[]; melody: string | null }[]>('/api/teams'))
      .map(({ name, members, melody }) => [name, members.length, melody !== null])
      .sort();
  see.equal('the teams of B', await teamsOf(b), [
    ['Day Larks', 2, false],
    ['Night Owls', 2, true],
  ]);
  const table = async (club: Club) =>
    (await club.series(trophyName)).table.rows.map(({ place, total, competitor }) => [
      place,
      total,
      competitor.name,
    ]);
  see.equal('the table', await table(b), await table(a));
  const owls = (await a.get<{ id: number; name: string; members: number[] }[]>('/api/teams')).find(
    ({ name }) => name === 'Night Owls',
  );
  await a.put(`/api/teams/${owls?.id}`, {
    name: 'Barn Owls',
    short_name: 'BOW',
    members: owls?.members,
  });
  const second = await takeOverUnasked(see, b, await a.export('teams-2', trophyName));
  see.equal('only the team changes', changing(second), ['teams: Barn Owls (updated)']);
  see.equal('the teams of B, renamed', await teamsOf(b), await teamsOf(a));
  await Promise.all([a.stop(), b.stop()]);
}

async function deleted(see: Checks, club: Club, bytes: Buffer) {
  await club.restart();
  const ben = await club.driver('Ben Hartley');
  const laps = await lapsOf(club, 'Ben Hartley');
  const response = await club.api.delete(`/api/drivers/${ben.id}`);
  see.ok('he is deleted', response.ok(), String(response.status()));
  const upload = await club.upload(bytes);
  see.equal(
    'nobody has to be matched',
    names(upload.content.drivers.filter(({ open }) => open)),
    [],
  );
  const preview = await club.preview(upload);
  const item = preview.drivers.find(({ name }) => name === 'Ben Hartley');
  see.equal(
    'he is shown as deleted and not taken',
    [item?.status, item?.taken],
    ['deleted', false],
  );
  await club.import(upload, preview);
  see.ok('he is not back', !names(await club.drivers()).includes('Ben Hartley'));
  const choices: Choices = { take_deleted: [item?.uuid ?? ''] };
  await club.import(upload, await club.preview(upload, choices), choices);
  see.equal('he is back when wanted, with his laps', await lapsOf(club, 'Ben Hartley'), laps);
  await club.stop();
}

/** Race control takes back who Tom of A is at B: every package asks about him
 * then, that from before the match and that of A, who has learned of it. */
async function apart(see: Checks, club: Club, first: Buffer, newest: Buffer) {
  await club.restart();
  const matched = async () => names((await club.drivers()).filter(({ connected }) => connected));
  see.equal('who was matched', await matched(), ['Mia Lindqvist', 'Thomas Okafor']);
  const { id } = await club.driver('Thomas Okafor');
  const before = await club.results();
  await call(club.api, 'DELETE', `/api/drivers/${id}/connections`);
  see.equal('who is matched still', await matched(), ['Mia Lindqvist']);
  const old = await club.upload(first);
  see.equal('who the first package asks about', names(old.content.drivers), ['Tom Okafor']);
  const upload = await club.upload(newest);
  see.equal(
    'who the newest asks about, with nobody suggested',
    upload.content.drivers.map(({ name, suggested, open, candidates }) => [
      name,
      suggested,
      open,
      candidates.map((candidate) => candidate.id),
    ]),
    [['Thomas Okafor', null, true, [id]]],
  );
  see.equal(
    'without an answer',
    await refusal(club, `/api/series-packages/${upload.id}/preview`, {}),
    '400 invalid_series_package_choice',
  );
  const choices: Choices = {
    drivers: Object.fromEntries(upload.content.drivers.map(({ uuid }) => [uuid, id])),
  };
  await club.import(upload, await club.preview(upload, choices), choices);
  see.equal('he is matched again', await matched(), ['Mia Lindqvist', 'Thomas Okafor']);
  see.equal('the results are as they were', await club.results(), before);
  await takeOverUnasked(see, club, newest);
  await club.stop();
}

/** Race control takes back who Tom of A is at B and says of the next package
 * that he is somebody new. What B drove stays with its own Thomas, also the
 * heat A corrected since; whatever came from elsewhere is the new one's, all
 * of it. Then B's package goes back to A, where both were one. */
async function apartAsNew(see: Checks, b: Club, a: Club, bytes: Buffer) {
  await Promise.all([a.restart(), b.restart()]);
  /** Which of the two drove each day. */
  const drove = async (club: Club) => {
    const days = ['Opening', 'Second day', 'Third day'].map(async (day) => {
      const entries = (await club.resultsOf(day)).flatMap(({ result }) => result.entries);
      const his = entries.filter(({ driver }) => isOkafor(driver));
      return [...new Set(his.map(({ driver }) => driver?.id))];
    });
    return Promise.all(days);
  };
  const table = async (club: Club) => (await seriesOf(club)).table;
  /** Takes the package over, whoever has to be matched as somebody new:
   * that one. */
  const takes = async (club: Club, pack: Buffer): Promise<number> => {
    const before = await club.drivers();
    const upload = await club.upload(pack);
    const open = upload.content.drivers.filter((driver) => driver.open);
    see.equal(`who has to be matched at ${club.name}`, names(open), ['Thomas Okafor']);
    const choices: Choices = { drivers: Object.fromEntries(open.map(({ uuid }) => [uuid, null])) };
    await club.import(upload, await club.preview(upload, choices), choices);
    const after = await everything(club);
    const added = (await club.drivers()).filter(({ id }) => !before.some((old) => old.id === id));
    see.equal(`who is new at ${club.name}`, names(added), ['Thomas Okafor']);
    const preview = await takeOverUnasked(see, club, pack);
    see.equal(`the same again changes nothing at ${club.name}`, changing(preview), []);
    see.equal(`the same again changed nothing at ${club.name}`, await everything(club), after);
    return added[0]?.id;
  };

  const { id } = await b.driver('Thomas Okafor');
  await call(b.api, 'DELETE', `/api/drivers/${id}/connections`);
  const other = await takes(b, bytes);
  see.equal('who of the two drove at B', await drove(b), [[other], [id], [other]]);
  const own = (await b.resultsOf('Second day')).flatMap(({ result }) => result.penalties ?? []);
  see.equal('what A corrected is there', own.length, 1);
  see.equal(
    'both are in the table once',
    (await table(b)).filter(({ name }) => name === 'Thomas Okafor').length,
    2,
  );

  const tom = (await a.driver('Thomas Okafor')).id;
  const opening = await a.resultsOf('Opening');
  const otherAtA = await takes(a, await b.export('apart-b'));
  see.equal('what A drove is as it was', await a.resultsOf('Opening'), opening);
  see.equal('who of the two drove at A', await drove(a), [[tom], [otherAtA], [tom]]);
  see.equal('the table at A as at B', await table(a), await table(b));
  await Promise.all([a.stop(), b.stop()]);
}

/** An import of drivers from a file changes who they are, not which. */
async function driversFile(see: Checks, club: Club, bytes: Buffer) {
  await club.restart();
  const before = await club.drivers();
  const file = await club.get<{ drivers: { first_name: string; short_name: string }[] }>(
    '/api/drivers/export.json',
  );
  file.drivers = file.drivers
    .filter(({ first_name }) => first_name === 'Elena' || first_name === 'Mia')
    .map((driver) => ({ ...driver, short_name: `${driver.first_name[0]}XF` }));
  await club.post('/api/drivers/import', { file, replace: ['Elena Ricci', 'Mia Lindqvist'] });
  const upload = await club.upload(bytes);
  see.equal('nobody is unknown', names(upload.content.drivers), []);
  const preview = await club.preview(upload);
  see.equal('no conflict', withStatus(preview, 'conflict'), []);
  await club.import(upload, preview);
  see.equal('nobody is there twice', names(await club.drivers()), names(before));
  see.equal('what the file said stays', await shortNames(club, 'Elena Ricci', 'Mia Lindqvist'), [
    'EXF',
    'MXF',
  ]);
  await club.stop();
}

/** Two clubs change the race profile of the series, each its own way: an
 * import never touches it, whatever the package has. */
async function ownProfiles(see: Checks, a: Club, b: Club) {
  await Promise.all([a.restart(), b.restart()]);
  type Profile = { uuid: string; name: string } & Record<string, unknown>;
  const saved = (club: Club) => club.get<{ id: string; profile: Profile }[]>('/api/races');
  const { uuid } = (await saved(a)).find(({ id }) => id === a.race)?.profile ?? fail('no profile');
  const own = async (club: Club) =>
    (await saved(club)).find(({ profile }) => profile.uuid === uuid) ??
    fail(`${club.name} has no race profile ${uuid}`);
  const change = async (club: Club, name: string, laps: number) => {
    const { id, profile } = await own(club);
    await club.put(`/api/races/${id}`, { ...profile, name, mode: { kind: 'laps', laps } });
  };
  /** Takes a package over that has another content of the profile; it is
   * shown by the name it has there, as everything is. */
  const takes = async (club: Club, from: Club, bytes: Buffer) => {
    const mine = await own(club);
    const preview = await takeOverUnasked(see, club, bytes);
    see.equal(
      `what the preview of ${club.name} says of the profile`,
      preview.race_profiles.map(({ name, status, reason, taken }) => [name, status, reason, taken]),
      [[(await own(from)).profile.name, 'kept', 'own_profile', false]],
    );
    see.equal(`${club.name} keeps its profile`, await own(club), mine);
    see.equal(`${club.name} has no other`, (await saved(club)).length, count);
    return changing(preview);
  };
  const count = (await saved(b)).length;
  const heats = (results: SavedResult[]) =>
    results
      .filter(({ result }) => result.kind === 'heat')
      .map(({ result }) => result.entries[0].laps);

  await change(a, 'Cup heats, short', 2);
  let before = await everything(b);
  see.equal(
    'changed at A only, B takes nothing',
    await takes(b, a, await a.export('profile-a1')),
    [],
  );
  see.equal('B is as it was', await everything(b), before);

  await change(b, 'Cup heats, long', 4);
  before = await everything(a);
  const [fromA, fromB] = [await a.export('profile-a2'), await b.export('profile-b2')];
  see.equal('changed on both sides, A takes nothing', await takes(a, b, fromB), []);
  see.equal('nor does B', await takes(b, a, fromA), []);
  see.equal('A is as it was', await everything(a), before);

  // B drives the last day by its own.
  await b.driveDay((await b.day('Final')).id, { track: b.track });
  const driven = await b.resultsOf('Final');
  see.equal('the laps of the heats at B', [...new Set(heats(driven))], [4]);
  const changes = await takes(a, b, await b.export('profile-b3'));
  see.equal(
    'A takes the day',
    changes.filter((item) => !item.startsWith('results:')),
    ['days: Final (updated)'],
  );
  const [atA, atB] = [await seriesOf(a), await seriesOf(b)];
  see.equal(
    'the results at A, with the rules of B',
    (await a.resultsOf('Final')).map(resultAsSeen),
    driven.map(resultAsSeen),
  );
  see.equal('the table', atA.table, atB.table);
  const plan = (name: string) =>
    ['practice', 'qualifying', 'race'].map((kind) => `${kind}: ${name}`);
  see.equal('the plan at A', atA.plan, plan('Cup heats, short'));
  see.equal('the plan at B', atB.plan, plan('Cup heats, long'));
  const opening = async (club: Club) => [...new Set(heats(await club.resultsOf('Opening')))];
  see.equal('the first day is as driven', [await opening(a), await opening(b)], [[3], [3]]);
  see.equal('and B takes nothing back', await takes(b, a, await a.export('profile-a3')), []);
  // The next day A plans is driven by the profile of A.
  await a.post('/api/evenings/plan', {
    series: (await a.series()).series.id,
    evenings: [{ name: 'Encore', track: a.track }],
  });
  await a.driveDay((await a.day('Encore')).id);
  see.equal('a day at A goes by its own', [...new Set(heats(await a.resultsOf('Encore')))], [2]);
  await Promise.all([a.stop(), b.stop()]);
}

/** A closes the series while B still drives and plans; `visitor` gets to
 * know it closed. */
async function closedSeries(see: Checks, a: Club, b: Club, visitor: Club) {
  const clubs = [a, b, visitor];
  await Promise.all(clubs.map((club) => club.restart()));
  const id = async (club: Club) => (await club.series()).series.id;
  const close = async (club: Club, closed: boolean) =>
    club.put(`/api/series/${await id(club)}/closed`, { closed });
  const isClosed = async (club: Club) =>
    (await club.get<{ series: { closed: boolean } }>(`/api/series/${await id(club)}`)).series
      .closed;
  const planning = async (club: Club) =>
    refusal(club, '/api/evenings/plan', {
      series: await id(club),
      evenings: [{ name: 'Not any more' }],
    });
  const days = (changes: string[]) => changes.filter((item) => !item.startsWith('results:'));

  await close(a, true);
  see.equal('closed, it takes no day', await planning(a), '409 series_closed');
  const closed = await a.export('closed-a1');
  await visitor.takeOver(closed);
  see.equal('the visitor has it closed', await isClosed(visitor), true);
  see.equal('the series of the visitor', await seriesOf(visitor), await seriesOf(a));
  see.equal('it takes no day there either', await planning(visitor), '409 series_closed');

  // B does not know yet: a day driven, one corrected, one added.
  await b.driveDay((await b.day('Final')).id, { track: b.track });
  const race = (await b.resultsOf('Second day')).find(({ result }) => result.kind === 'meeting');
  await b.post(`/api/results/${race?.id}/penalties`, {
    driver: race?.result.entries[0].driver?.id,
    name: 'Wrong tires',
    penalty: { kind: 'disqualified' },
  });
  await b.post('/api/evenings/plan', {
    series: await id(b),
    evenings: [{ name: 'Encore', date: '2027-05-07' }],
  });
  const fromB = await b.export('closed-b1');
  for (const club of [a, visitor]) {
    const preview = await takeOverUnasked(see, club, fromB);
    see.equal(`what ${club.name} takes`, days(changing(preview)), [
      'days: Encore (new)',
      'days: Final (updated)',
    ]);
    see.equal(
      `the series of ${club.name} in the preview`,
      [preview.series.status, preview.series.reason, preview.series.taken],
      ['kept', 'newer_here', false],
    );
    see.equal(`it is closed still at ${club.name}`, await isClosed(club), true);
  }
  see.equal('the table at A', (await seriesOf(a)).table, (await seriesOf(b)).table);

  const preview = await takeOverUnasked(see, b, await a.export('closed-a2'));
  see.equal('B takes that it is closed', changing(preview), [`series: ${seriesName} (updated)`]);
  see.equal(
    'and the preview says so',
    preview.series.differences?.map(({ field }) => field),
    ['closed'],
  );
  see.equal('it is closed at B', await isClosed(b), true);
  await same(see, a, b, 'closed');
  await same(see, a, visitor, 'closed-visitor');

  // Opened again at B, and changed at A.
  await close(b, false);
  await close(a, false);
  const { name, kind, scheme, tie_break } = (
    await a.get<{ series: Record<string, unknown> }>(`/api/series/${await id(a)}`)
  ).series;
  await a.put(`/api/series/${await id(a)}`, { name, kind, scheme, tie_break, drop_results: 2 });
  await close(a, true);
  const fromA = await a.upload(await b.export('closed-b2'));
  see.equal('changed on both sides', withStatus(await a.preview(fromA), 'conflict'), [
    `series: ${seriesName}`,
  ]);
  const uuid = readPackage(closed).document.series.uuid;
  const choices: Choices = { conflicts: { [uuid]: 'there' } };
  await a.import(fromA, await a.preview(fromA, choices), choices);
  see.equal('open again at A, as chosen', await isClosed(a), false);
  await takeOverUnasked(see, visitor, await a.export('closed-a3'));
  see.equal('and at the visitor, unasked', await isClosed(visitor), false);
  await same(see, a, visitor, 'open-visitor');
  await takeOverUnasked(see, b, await a.export('closed-a4'));
  await same(see, a, b, 'open');
  await Promise.all(clubs.map((club) => club.stop()));
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
