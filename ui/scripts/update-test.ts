// The update test of the check before a release (see "Before a release:
// the check" in `docs/development/releasing.md`): an installation of the
// previous version, updated to this one. Run by hand, never in CI:
//
//   pnpm update-test <out-folder> [--previous <tag>] [--backup <file>]
//                                 [--current-binary <file>] [--previous-src <dir>]
//                                 [--previous-binary <file>] [--previous-target <dir>] [--keep]
//
// 1. Checks out the previous version (the last tag unless given) into a
//    worktree in <out-folder> and builds its service there, into a target
//    folder of its own; builds this version's service. Either may be given
//    built already, and the worktree made already (`usage` in
//    `update-test-lib.ts`).
// 2. Starts the previous version on a fresh data folder in <out-folder>
//    and fills it over its HTTP API: users, an API token, drivers and cars
//    with photos, a team, a track profile with a logo, race profiles with
//    fuel, tires and rain and with rain alone, a track profile for each
//    device kind renamed since under its old name, a practice, a race evening
//    with a race, a series with rounds with and without a name, an evening
//    whose race in heats counts for one of them, with more drivers than
//    lanes and the metre lap, an evening under way, a preset, a theme, a
//    layout, a certificate design, the example plugin approved, changed
//    backup settings; copies the data for step 5, downloads a backup and
//    starts a race on the simulator that it kills mid-run (SIGKILL), so the
//    journal holds a race interrupted by a crash.
// 3. Starts this version on a copy of that data folder and checks: it
//    starts, brings the database up to date (with its backup before the
//    update), lists everything it held, reads every profile, those with
//    renamed device kinds and with rain alone unchanged in what they say,
//    offers the interrupted race, continues it with its laps and saves its
//    result, and restores the old backup to what it held.
// 4. Updates a small installation for each choice of who speaks the
//    announcements that versions up to 0.3.0 had, with a Piper voice, one
//    that is gone and eSpeak NG chosen, and checks the table made of it.
// 5. Starts this version on the data copied before the interrupted race: the
//    series' tables say the same, each round is one evening of the same
//    name, everyone in the race in heats is in the one list of drivers, and
//    the evening under way goes on to its end and counts for its series.
// 6. With --backup: restores that file in this version on a fresh data
//    folder, logs in with a password set by `reset-password` on the copy,
//    and lists what it holds.
// 7. The way back, as notes: the previous version started on the updated
//    data folder, and, each in a fresh data folder of the previous version, a
//    backup of this version and the backup made before the update restored.
//    Whatever goes wrong there is a note too, never a failure.
//
// It writes `update-test.json` and `update-test.md` into <out-folder>, keeps
// the data folders there, stops every service it started and removes the
// worktree it made (unless --keep). It changes nothing in the repository. Exit code
// 1 if a step failed.

import { spawnSync, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { request, type APIRequestContext } from 'playwright';
import {
  buildServer,
  call,
  command,
  fail,
  freePort,
  logIn,
  repoDir,
  serverLog,
  setUpAdministrator,
  sleep,
  startServer,
  stopServer,
  waitForServer,
} from './service.ts';
import { cars, drive, drivers, fourLanes, RaceWatch, type Car } from './race.ts';
import {
  compareInventories,
  contentChanges,
  contentsOf,
  formerOutputs,
  formerSpeech,
  inventoryLists,
  isInside,
  keysOf,
  lastError,
  lapsByLane,
  lapsLost,
  nothingLost,
  oldKindProblem,
  oldKindTracks,
  parseArgs,
  passed,
  raceDayProblems,
  rainOnly,
  rainOnlyProblem,
  reportMarkdown,
  sameInventory,
  speechProblem,
  speechVoices,
  updateBackups,
  type Contents,
  type Inventory,
  type EveningRead,
  type ListComparison,
  type RaceDaysRead,
  type SeriesRead,
  type Step,
  type UpdateReport,
} from './update-test-lib.ts';

const adminName = 'admin';
const password = randomUUID();
/** The cars on the simulator: lap times a little apart. */
const fourCars: Car[] = [0, 1, 2, 3].map((lane) => ({ lane, lapMs: 2400 + lane * 150 }));

const steps: Step[] = [];

function note(name: string, ok: boolean | null, detail: string) {
  steps.push({ name, ok, detail });
  console.log(`${ok === null ? 'note' : ok ? 'ok  ' : 'FAIL'}  ${name}: ${detail}`);
}

/** Runs `work` as step `name`: a failure is noted, and the test goes on. */
async function step<T>(name: string, work: () => Promise<T>): Promise<T | null> {
  try {
    return await work();
  } catch (error) {
    note(name, false, error instanceof Error ? error.message : String(error));
    return null;
  }
}

/** Notes what `work` says of the way back. If it fails that is a note too:
 * the way back never fails the test. */
async function wayBackNote(name: string, work: () => Promise<string>) {
  let detail;
  try {
    detail = await work();
  } catch (error) {
    detail = `fails: ${lastError(error instanceof Error ? error.message : String(error))}`;
  }
  note(name, null, detail);
}

function git(...args: string[]): string {
  const done = spawnSync('git', args, { cwd: repoDir, encoding: 'utf8' });
  if (done.status !== 0) fail(`git ${args.join(' ')}: ${done.stderr.trim()}`);
  return done.stdout.trim();
}

// ---------------------------------------------------------------------------
// Services

interface Running {
  server: ChildProcess;
  base: string;
  api: APIRequestContext;
}

const running = new Set<ChildProcess>();

/** Starts `binary` on `dataDir` (from `cwd`) on a free port and waits until
 * it answers. */
async function start(binary: string, dataDir: string, cwd = repoDir): Promise<Running> {
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const server = startServer(binary, port, dataDir, '127.0.0.1', cwd);
  running.add(server);
  await waitForServer(base, server);
  const api = await request.newContext({ baseURL: base });
  return { server, base, api };
}

async function stop(service: Running | null, kill = false) {
  if (service === null) return;
  await service.api.dispose();
  if (kill) {
    const ended = new Promise((done) => service.server.once('exit', done));
    service.server.kill('SIGKILL');
    await ended;
  } else {
    await stopServer(service.server);
  }
  running.delete(service.server);
}

/** Starts `binary` on `dataDir` and says whether it answered within 20 s
 * or ended first, with its last lines; stops it again. */
async function tryStart(binary: string, dataDir: string, cwd: string) {
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const server = startServer(binary, port, dataDir, '127.0.0.1', cwd);
  running.add(server);
  let answered = false;
  for (let i = 0; i < 200 && server.exitCode === null && !answered; i++) {
    try {
      answered = (await fetch(`${base}/api/me`)).ok;
    } catch {
      // Not listening yet.
    }
    if (!answered) await sleep(100);
  }
  const exitCode = server.exitCode;
  await stopServer(server);
  running.delete(server);
  return { answered, exitCode, output: serverLog().slice(-8).join('\n').trim() };
}

// ---------------------------------------------------------------------------
// The inventory

/** What the lists hold: their keys, and their items by key. */
async function inventory(api: APIRequestContext): Promise<{ keys: Inventory; contents: Contents }> {
  const keys: Inventory = {};
  const contents: Contents = {};
  for (const [name, path] of Object.entries(inventoryLists)) {
    const response = await api.get(path);
    if (response.ok()) {
      const body: unknown = await response.json();
      keys[name] = keysOf(body);
      contents[name] = contentsOf(body);
    } else {
      keys[name] = { error: `${response.status()} ${(await response.text()).slice(0, 200)}` };
    }
  }
  return { keys, contents };
}

/** Notes the fields of the items in `before` that `after` lacks or holds
 * otherwise. Notes, not failures: a format may move a field (into another
 * section) or raise its version, so each must be looked at by hand. */
function noteFields(name: string, before: Contents, after: Contents) {
  const { lost, changed } = contentChanges(before, after);
  const few = (paths: string[]) =>
    paths.length > 20
      ? `${paths.slice(0, 20).join(', ')} and ${paths.length - 20} more`
      : paths.join(', ');
  note(
    name,
    null,
    lost.length + changed.length === 0
      ? 'every field as before'
      : [
          lost.length > 0 ? `gone (moved or dropped? check): ${few(lost)}` : '',
          changed.length > 0 ? `other values: ${few(changed)}` : '',
        ]
          .filter((part) => part !== '')
          .join('; '),
  );
}

/** The profiles of `list` (`tracks` or `races`) that `GET` one by one does
 * not read. */
async function unreadable(api: APIRequestContext, list: 'tracks' | 'races', keys: string[]) {
  const failed: string[] = [];
  for (const id of keys) {
    const response = await api.get(`/api/${list}/${encodeURIComponent(id)}`);
    if (!response.ok()) failed.push(`${id} (${response.status()})`);
  }
  return failed;
}

const keysIn = (found: Inventory, list: string) => {
  const keys = found[list];
  return Array.isArray(keys) ? keys : [];
};

// ---------------------------------------------------------------------------
// Filling the previous version

const photo = (color: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 100"><rect width="80" height="100" fill="${color}"/><circle cx="40" cy="38" r="18" fill="#f1d3b3"/></svg>`;

async function putSvg(api: APIRequestContext, path: string, svg: string) {
  const response = await api.put(path, {
    headers: { 'Content-Type': 'image/svg+xml' },
    data: Buffer.from(svg),
  });
  if (!response.ok()) fail(`PUT ${path}: ${response.status()} ${await response.text()}`);
}

interface Seeded {
  driverIds: number[];
  carIds: number[];
  track: string;
  race: string;
  long: string;
}

async function newRaceProfile(api: APIRequestContext, changes: Record<string, unknown>) {
  const races = await call<{ id: string; profile: Record<string, unknown> }[]>(
    api,
    'GET',
    '/api/races',
  );
  const base = races.find((race) => race.id === 'laps-10') ?? races[0];
  if (base === undefined) fail('No race profile to start from.');
  return (await call<{ id: string }>(api, 'POST', '/api/races', { ...base.profile, ...changes }))
    .id;
}

async function seatFour(api: APIRequestContext, seeded: Seeded, kind: string, race: string) {
  await command(api, { type: 'select_track', id: seeded.track });
  await command(api, { type: 'select_kind', kind });
  await command(api, { type: 'select_race', id: race });
  for (const lane of [0, 1, 2, 3]) {
    await command(api, {
      type: 'assign_lane',
      lane,
      driver: seeded.driverIds[lane],
      car: seeded.carIds[lane],
      team: null,
      co_drivers: [],
    });
  }
}

async function backToSetup(api: APIRequestContext, watch: RaceWatch) {
  await watch.until('the run to end', (s) => s.state === 'over');
  await sleep(1500);
  await command(api, { type: 'back_to_setup' });
  await watch.until('setup', (s) => s.state === 'setup');
}

/** What every installation of the previous version gets: the people, the
 * profiles and their settings. Fails if any part is refused. */
async function seedBasics(api: APIRequestContext): Promise<Seeded> {
  await setUpAdministrator(api, adminName, password);
  await call(api, 'POST', '/api/users', { name: 'marshal', password, role: 'race_control' });
  await call(api, 'POST', '/api/tokens', { name: 'Timing board', role: 'race_control' });
  const driverIds: number[] = [];
  for (const driver of drivers.slice(0, 4)) {
    driverIds.push((await call<{ id: number }>(api, 'POST', '/api/drivers', driver)).id);
  }
  await putSvg(api, `/api/drivers/${driverIds[0]}/photo`, photo('#0ea5e9'));
  const carIds: number[] = [];
  for (const car of cars) {
    carIds.push((await call<{ id: number }>(api, 'POST', '/api/cars', car)).id);
  }
  await putSvg(api, `/api/cars/${carIds[0]}/photo`, photo('#f97316'));
  await call(api, 'POST', '/api/teams', {
    name: 'Night Owls',
    short_name: 'NOW',
    members: driverIds.slice(0, 2),
  });
  const track = (await call<{ id: string }>(api, 'POST', '/api/tracks', fourLanes)).id;
  await putSvg(api, `/api/tracks/${encodeURIComponent(track)}/logo`, photo('#22c55e'));
  const fuel = (
    await call<{ id: string; profile: Record<string, unknown> }[]>(api, 'GET', '/api/races')
  ).find((race) => race.id === 'laps-10')?.profile.fuel as Record<string, unknown> | undefined;
  const race = await newRaceProfile(api, {
    name: 'Fuel and rain',
    mode: { kind: 'laps', laps: 5 },
    ...(fuel ? { fuel: { ...fuel, consumption_per_lap: 4 } } : {}),
    tires: { wear_per_lap: 3, change_s: 2 },
    rain: { warning_s: 2, random: null },
  });
  const long = await newRaceProfile(api, { name: 'Long race', mode: { kind: 'laps', laps: 500 } });
  return { driverIds, carIds, track, race, long };
}

/** The profiles whose format changed since an older version, by their id
 * there: a track profile for each renamed device kind under its old name,
 * and a race profile with rain but no tire wear. Each on its own, as the
 * version may refuse some. */
interface OldFormats {
  tracks: { id: string; made: (typeof oldKindTracks)[number] }[];
  rain: string | null;
  refused: string[];
}

async function seedOldFormats(api: APIRequestContext): Promise<OldFormats> {
  const old: OldFormats = { tracks: [], rain: null, refused: [] };
  const attempt = async (name: string, work: () => Promise<void>) => {
    try {
      await work();
    } catch (error) {
      old.refused.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
    }
  };
  for (const made of oldKindTracks) {
    await attempt(made.name, async () => {
      const { id } = await call<{ id: string }>(api, 'POST', '/api/tracks', made);
      old.tracks.push({ id, made });
    });
  }
  await attempt('rain without tires', async () => {
    old.rain = await newRaceProfile(api, { name: 'Rain only', tires: null, rain: rainOnly });
  });
  return old;
}

/** Runs: a practice, and a race evening of one race, which a series gets. */
async function seedRuns(api: APIRequestContext, watch: RaceWatch, seeded: Seeded) {
  await seatFour(api, seeded, 'practice', seeded.race);
  await command(api, { type: 'start' });
  await drive(api, watch, fourCars, 2);
  await command(api, { type: 'end' });
  await backToSetup(api, watch);
  const template = await call<{ id: number }>(api, 'POST', '/api/evenings/templates', {
    name: 'Club evening',
    sections: [{ kind: 'race', race_profile: seeded.race }],
  });
  await seatFour(api, seeded, 'race', seeded.race);
  const evening = await call<{ id: number }>(api, 'POST', '/api/evenings', {
    template: template.id,
    name: 'Update test evening',
  });
  await watch.until('the evening to be set up', (s) => s.state === 'setup');
  await sleep(500);
  await command(api, { type: 'start' });
  await drive(api, watch, fourCars, 5);
  await backToSetup(api, watch);
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const race = results.find((result) => result.kind === 'race');
  if (race === undefined) fail('The race of the evening saved no result.');
  // Up to 0.3.0 it did not close by itself.
  const { evening: driven } = await call<{ evening: { finished_at: string | null } }>(
    api,
    'GET',
    `/api/evenings/${evening.id}`,
  );
  if (driven.finished_at === null) {
    await call(api, 'POST', `/api/evenings/${evening.id}/finish`);
  }
  const series = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Update Cup',
    kind: 'drivers',
    scheme: { points: [10, 8, 6, 5] },
  });
  await call(api, 'POST', `/api/series/${series.id}/assign`, { result: race.id });
}

/** The race evening under way that `seedRaceDays` leaves, and who drives. */
interface OpenEvening {
  id: number;
  drivers: number[];
  series: number;
  /** The round of the series it was chosen to count for; `null` where the
   * version had no such choice. */
  round: number | null;
}

/** Drives the race in heats set up, entering the metre laps wherever they
 * are asked for, to its result. */
async function driveHeats(api: APIRequestContext, watch: RaceWatch) {
  const lanes = () => watch.snapshot?.track.lanes.map(({ driver }) => driver !== null) ?? [];
  await command(api, { type: 'start' });
  for (;;) {
    await watch.until('the heat to start', (s) => s.state === 'running');
    const seated = lanes();
    await drive(
      api,
      watch,
      fourCars.filter(({ lane }) => seated[lane]),
      Number.MAX_SAFE_INTEGER,
      { halt: () => watch.snapshot?.state === 'between_runs' },
    );
    if (watch.snapshot?.state === 'metre_laps') {
      const marks = lanes().map((driven, lane) => (driven ? 40 - lane * 10 : 0));
      await command(api, { type: 'enter_metre_laps', marks });
      await watch.until('the metre laps to be in', (s) => s.state !== 'metre_laps');
    }
    if (watch.snapshot?.state === 'over') break;
    await command(api, { type: 'start' });
  }
  await backToSetup(api, watch);
}

/** Series and race evenings as a club has them: a series with rounds with
 * and without a name, a finished evening whose race in heats, with more
 * drivers than lanes and the metre lap, counts for a round without one, and
 * an evening under way, its practice driven and that race set up next. */
async function seedRaceDays(
  api: APIRequestContext,
  watch: RaceWatch,
  seeded: Seeded,
): Promise<OpenEvening> {
  const more: number[] = [];
  for (const driver of drivers.slice(4)) {
    more.push((await call<{ id: number }>(api, 'POST', '/api/drivers', driver)).id);
  }
  const all = [...seeded.driverIds, ...more];
  const entrants = all.map((driver) => ({ driver, car: null }));
  const heats = await newRaceProfile(api, {
    name: 'Heats with the metre lap',
    mode: { kind: 'time', duration_s: 9 },
    time_end: 'metre_lap',
    meeting: { format: 'heats_and_final', seeding: 'spread' },
  });
  const series = await call<{ id: number }>(api, 'POST', '/api/series', {
    name: 'Winter Cup',
    kind: 'drivers',
    scheme: { points: [10, 8, 6, 5, 4, 3], fastest_lap: 1 },
  });
  const rounds: number[] = [];
  for (const [name, date] of [
    ['', '2026-10-02'],
    ['Finale', '2027-03-05'],
    ['', '2027-02-05'],
  ]) {
    const { rounds: made } = await call<{ rounds: { id: number }[] }>(
      api,
      'POST',
      `/api/series/${series.id}/rounds`,
      { name, date, track: seeded.track },
    ).then((answer) =>
      'rounds' in answer
        ? answer
        : call<SeriesRead>(api, 'GET', `/api/series/${series.id}`).then((read) => read.series),
    );
    const id = made.map((round) => round.id).find((round) => !rounds.includes(round));
    if (id === undefined) fail('The round was not made.');
    rounds.push(id);
  }
  const begin = async (name: string, sections: { kind: string; race_profile: string }[]) => {
    const template = await call<{ id: number }>(api, 'POST', '/api/evenings/templates', {
      name: `Plan of ${name}`,
      sections,
    });
    const { id } = await call<{ id: number }>(api, 'POST', '/api/evenings', {
      template: template.id,
      name,
    });
    await sleep(500);
    return id;
  };

  await command(api, { type: 'select_track', id: seeded.track });
  const race = { kind: 'race', race_profile: heats };
  const finished = await begin('Autumn night', [race]);
  await command(api, { type: 'set_entrants', entrants });
  await driveHeats(api, watch);
  const { evening } = await call<{ evening: EveningRead }>(api, 'GET', `/api/evenings/${finished}`);
  if (evening.finished_at === null) await call(api, 'POST', `/api/evenings/${finished}/finish`);
  const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
  const overall = results.find((result) => result.kind === 'meeting');
  if (overall === undefined) fail('The race in heats saved no overall result.');
  await call(api, 'POST', `/api/series/${series.id}/assign`, {
    result: overall.id,
    round: rounds[0],
  });

  await seatFour(api, seeded, 'practice', seeded.race);
  const open = await begin('Open night', [{ kind: 'practice', race_profile: seeded.race }, race]);
  await command(api, { type: 'start' });
  await drive(api, watch, fourCars, 2);
  await command(api, { type: 'end' });
  await backToSetup(api, watch);
  await sleep(500);
  await command(api, { type: 'set_entrants', entrants });
  // Up to 0.3.0 race control chose the series in setup.
  const choice = { series: series.id, round: rounds[2] };
  const chosen = (await api.put('/api/series/choice', { data: { choice } })).ok();
  return { id: open, drivers: all, series: series.id, round: chosen ? rounds[2] : null };
}

/** The series with their tables, the race evenings and the names of the
 * stored plans. */
async function readRaceDays(api: APIRequestContext): Promise<RaceDaysRead> {
  const each = <T>(list: string, path: string) =>
    api
      .get(list)
      .then((response) => response.json())
      .then((body) => Promise.all(keysOf(body).map((id) => call<T>(api, 'GET', `${path}/${id}`))));
  const templates = await call<{ name: string }[]>(api, 'GET', '/api/evenings/templates');
  return {
    series: await each<SeriesRead>('/api/series', '/api/series'),
    evenings: (await each<{ evening: EveningRead }>('/api/evenings', '/api/evenings')).map(
      ({ evening }) => evening,
    ),
    plans: templates.map(({ name }) => name),
  };
}

/** This version on `dataDir`, the previous version's data with the evening
 * `open` under way: the series and evenings `before`, the one list of
 * drivers, and the evening driven to its end. */
async function raceDayUpdate(
  binary: string,
  dataDir: string,
  before: RaceDaysRead,
  open: OpenEvening,
) {
  const service = await start(binary, dataDir);
  const { api } = service;
  await logIn(api, adminName, password);
  const problems = raceDayProblems(before, await readRaceDays(api));
  note(
    'series and race evenings',
    problems.length === 0,
    problems.length === 0
      ? `the tables of ${before.series.length} series say the same, and each round is a race day of the same name`
      : problems.join('; '),
  );
  const watch = new RaceWatch(service.base, 'update-test');
  await watch.untilStatus('the status', () => true);
  const field = (watch.status?.field ?? []) as { driver: { id: number } | null }[];
  const ids = field.map(({ driver }) => driver?.id);
  note(
    'one list of drivers',
    JSON.stringify(ids) === JSON.stringify(open.drivers),
    `${open.drivers.length} drivers of the race in heats before, ${ids.length} in the list after`,
  );
  await step('open race evening goes on', async () => {
    await driveHeats(api, watch);
    await sleep(500);
    const { evening } = await call<{ evening: EveningRead }>(
      api,
      'GET',
      `/api/evenings/${open.id}`,
    );
    const { series } = await call<SeriesRead>(api, 'GET', `/api/series/${open.series}`);
    const counts = series.rounds.find((round) => round.evening === open.id);
    const ended =
      evening.finished_at !== null && evening.sections.every((s) => s.status === 'done');
    const counted = open.round === null || (counts?.id === open.round && counts.race !== null);
    note(
      'open race evening goes on',
      ended && counted,
      `${ended ? 'driven to its end and closed' : 'not closed'}; ${counted ? 'its race counts for the round chosen before' : `its race does not count for round ${open.round}`}`,
    );
  });
  watch.close();
  await stop(service);
}

/** Extensions and settings; each part on its own, as an older version may
 * not have all of them. */
async function seedExtras(api: APIRequestContext, dataDir: string, src: string) {
  const parts: [string, () => Promise<unknown>][] = [
    [
      'preset',
      () =>
        call(api, 'POST', '/api/presets', {
          name: 'TV lanes 1 and 2',
          settings: { lanes: [1, 2] },
          in_menu: true,
        }),
    ],
    [
      'theme',
      () => call(api, 'POST', '/api/themes', { name: 'Club colours', copy_of: 'slotpilot-neon' }),
    ],
    ['layout', () => call(api, 'POST', '/api/layouts', { name: 'Club layout' })],
    [
      'certificate design',
      () => call(api, 'POST', '/api/certificate-designs', { name: 'Club certificate' }),
    ],
    [
      'example plugin',
      async () => {
        const example = join(src, 'examples', 'plugins', 'board-view');
        if (!existsSync(example)) fail('the previous version has no example plugin board-view');
        cpSync(example, join(dataDir, 'extensions', 'board-view'), { recursive: true });
        await call(api, 'PUT', '/api/extensions/board-view/approval', { approved: true });
      },
    ],
    [
      'backup settings',
      async () => {
        const auto = await call<{ settings?: Record<string, unknown> }>(
          api,
          'GET',
          '/api/backup/auto',
        );
        const settings = auto.settings ?? (auto as Record<string, unknown>);
        await call(api, 'PUT', '/api/backup/auto', {
          ...pick(settings, ['schedule', 'time', 'weekday', 'after_race', 'voices', 'target']),
          keep: 7,
        });
      },
    ],
  ];
  const refused: string[] = [];
  for (const [name, work] of parts) {
    try {
      await work();
    } catch (error) {
      refused.push(`${name}: ${error instanceof Error ? error.message : String(error)}`);
    }
  }
  return refused;
}

const pick = (record: Record<string, unknown>, keys: string[]) =>
  Object.fromEntries(keys.filter((key) => key in record).map((key) => [key, record[key]]));

// ---------------------------------------------------------------------------
// The test

async function main() {
  let args;
  try {
    args = parseArgs(process.argv.slice(2));
  } catch (error) {
    fail(error instanceof Error ? error.message : String(error));
  }
  const out = resolve(args.out);
  if (isInside(repoDir, out)) fail(`${out} lies in the repository; give a folder outside it.`);
  if (existsSync(out) && readdirSync(out).length > 0) fail(`${out} is not empty.`);
  mkdirSync(out, { recursive: true });
  const previous = args.previous ?? git('describe', '--tags', '--abbrev=0');
  const current = git('rev-parse', '--short', 'HEAD');
  const ownSrc = args.previousSrc === null;
  const src = ownSrc ? join(out, 'previous-src') : resolve(args.previousSrc!);
  const previousTarget = resolve(args.previousTarget ?? join(out, 'target-previous'));
  const currentTarget = resolve(repoDir, process.env.CARGO_TARGET_DIR ?? 'target');
  if (args.previousBinary === null && previousTarget === currentTarget) {
    fail('The previous version needs a target folder of its own (--previous-target).');
  }
  const report: UpdateReport = { previous, current, steps, update: [], restore: [] };
  const finish = () => {
    report.update = updateComparison;
    report.restore = restoreComparison;
    writeFileSync(join(out, 'update-test.json'), `${JSON.stringify(report, null, 2)}\n`);
    writeFileSync(join(out, 'update-test.md'), reportMarkdown(report));
  };
  let updateComparison: ListComparison[] = [];
  let restoreComparison: ListComparison[] = [];
  process.once('SIGINT', () => {
    for (const server of running) server.kill('SIGKILL');
    process.exit(130);
  });

  try {
    // 1. Both versions.
    if (ownSrc) git('worktree', 'add', '--detach', src, previous);
    const oldBinary = args.previousBinary
      ? resolve(args.previousBinary)
      : buildServer(src, previousTarget);
    const newBinary = args.currentBinary ? resolve(args.currentBinary) : buildServer();
    for (const binary of [oldBinary, newBinary]) {
      if (!existsSync(binary)) fail(`No service binary at ${binary}.`);
    }

    // 2. The previous version, filled.
    const oldData = join(out, 'data-previous');
    mkdirSync(oldData);
    let old: Running | null = await start(oldBinary, oldData, src);
    note('previous version starts', true, `${previous} on ${oldData}`);
    let oldApi: APIRequestContext = old.api;
    const seeded = await seedBasics(oldApi);
    let watch = new RaceWatch(old.base, 'update-test');
    await seedRuns(oldApi, watch, seeded);
    const openEvening = await seedRaceDays(oldApi, watch, seeded);
    const raceDays = await readRaceDays(oldApi);
    const oldFormats = await seedOldFormats(oldApi);
    const refused = [...oldFormats.refused, ...(await seedExtras(oldApi, oldData, src))];
    note(
      'previous version filled',
      refused.length === 0 ? true : null,
      refused.length === 0 ? 'everything accepted' : `refused: ${refused.join('; ')}`,
    );
    const atBackup = await inventory(oldApi);
    const backup = await oldApi.get('/api/backup');
    if (!backup.ok()) fail(`GET /api/backup: ${backup.status()}`);
    const backupFile = join(out, 'previous-backup.zip');
    writeFileSync(backupFile, await backup.body());
    // The same data once more without the interrupted race.
    const raceDayData = join(out, 'data-race-days');
    watch.close();
    await stop(old);
    cpSync(oldData, raceDayData, { recursive: true, preserveTimestamps: true });
    old = await start(oldBinary, oldData, src);
    oldApi = old.api;
    await logIn(oldApi, adminName, password);
    watch = new RaceWatch(old.base, 'update-test');
    // The race interrupted by a crash.
    await seatFour(oldApi, seeded, 'race', seeded.long);
    await command(oldApi, { type: 'start' });
    await drive(oldApi, watch, fourCars, Number.MAX_SAFE_INTEGER, {
      halt: () => Math.max(...(watch.snapshot?.standings.map((s) => s.laps) ?? [0])) >= 6,
    });
    // The journal's race clock is written at most once a second.
    await sleep(1500);
    const lapsAtCrash = lapsByLane(watch.snapshot?.standings ?? []);
    watch.close();
    await stop(old, true);
    old = null;
    note('race interrupted', true, `killed mid-race with laps ${JSON.stringify(lapsAtCrash)}`);

    // 3. This version on a copy.
    const newData = join(out, 'data-current');
    // With the files' times, as an update leaves them: the versions of the
    // photos and logos are made from them.
    cpSync(oldData, newData, { recursive: true, preserveTimestamps: true });
    const started = Date.now();
    const updated = await step('this version starts on the old data', () =>
      start(newBinary, newData),
    );
    if (updated === null) return;
    note('this version starts on the old data', true, `answered in ${Date.now() - started} ms`);
    const backups = existsSync(join(newData, 'backups'))
      ? updateBackups(readdirSync(join(newData, 'backups')))
      : [];
    note(
      'backup before the update',
      null,
      backups.length > 0
        ? `written: ${backups.join(', ')}`
        : 'none written (no migration pending, or the backup folder is elsewhere)',
    );
    await logIn(updated.api, adminName, password);
    const updatedLists = await inventory(updated.api);
    const afterUpdate = updatedLists.keys;
    updateComparison = compareInventories(atBackup.keys, afterUpdate);
    note(
      'nothing lost in the update',
      nothingLost(updateComparison),
      updateComparison
        .filter((c) => c.error !== null || c.missing.length > 0)
        .map((c) => `${c.list}: ${c.error ?? `missing ${c.missing.join(', ')}`}`)
        .join('; ') || 'every list holds what it held',
    );
    noteFields('fields kept in the update', atBackup.contents, updatedLists.contents);
    const badTracks = await unreadable(updated.api, 'tracks', keysIn(afterUpdate, 'tracks'));
    const badRaces = await unreadable(updated.api, 'races', keysIn(afterUpdate, 'races'));
    note(
      'every profile read',
      badTracks.length + badRaces.length === 0,
      badTracks.length + badRaces.length === 0
        ? `${keysIn(afterUpdate, 'tracks').length} track and ${keysIn(afterUpdate, 'races').length} race profiles`
        : `unreadable: ${[...badTracks, ...badRaces].join(', ')}`,
    );

    const problems = [
      ...oldFormats.tracks.map(({ id, made }) =>
        oldKindProblem(made, updatedLists.contents.tracks?.[id]),
      ),
      ...(oldFormats.rain === null
        ? []
        : [rainOnlyProblem(updatedLists.contents.races?.[oldFormats.rain])]),
    ].filter((problem) => problem !== null);
    note(
      'profiles in the older format',
      problems.length === 0,
      problems.length === 0
        ? `${oldFormats.tracks.length} track profiles with renamed device kinds and ${oldFormats.rain === null ? 'no' : 'a'} race profile with rain alone arrived`
        : problems.join('; '),
    );

    // The interrupted race.
    const newWatch = new RaceWatch(updated.base, 'update-test');
    await step('interrupted race offered', async () => {
      await newWatch.untilStatus('the recovery offer', (s) => s.recovery != null, 15_000);
      note('interrupted race offered', true, JSON.stringify(newWatch.status?.recovery));
    });
    await step('interrupted race continued', async () => {
      await command(updated.api, { type: 'recover_run' });
      await newWatch.until('the recovered race', (s) => s.state === 'paused');
      const lost = lapsLost(lapsAtCrash, lapsByLane(newWatch.snapshot?.standings ?? []));
      note(
        'interrupted race continued',
        lost.length === 0,
        lost.length === 0
          ? `paused with laps ${JSON.stringify(lapsByLane(newWatch.snapshot?.standings ?? []))}`
          : `laps lost: ${JSON.stringify(lost)}`,
      );
      const resultsBefore = keysIn(afterUpdate, 'results').length;
      await command(updated.api, { type: 'resume' });
      const goal = Math.max(...Object.values(lapsAtCrash)) + 2;
      await drive(updated.api, newWatch, fourCars, goal);
      await command(updated.api, { type: 'end' });
      await backToSetup(updated.api, newWatch);
      const results = itemsCount(await call(updated.api, 'GET', '/api/results'));
      note(
        'result of the continued race saved',
        results > resultsBefore,
        `${resultsBefore} results before, ${results} after`,
      );
    });
    newWatch.close();

    // The old backup restored.
    const currentBackup = await updated.api.get('/api/backup');
    const currentBackupFile = join(out, 'current-backup.zip');
    if (currentBackup.ok()) writeFileSync(currentBackupFile, await currentBackup.body());
    await step('old backup restored', async () => {
      const response = await updated.api.post('/api/backup/restore', {
        headers: { 'Content-Type': 'application/zip' },
        data: readFileSync(backupFile),
      });
      if (!response.ok()) fail(`${response.status()} ${await response.text()}`);
      await logIn(updated.api, adminName, password);
      const restored = await inventory(updated.api);
      // What the update adds, a race evening for each round, the restore
      // adds too: it brings the backup up to date.
      restoreComparison = compareInventories(afterUpdate, restored.keys);
      noteFields('fields kept in the restore', atBackup.contents, restored.contents);
      note(
        'old backup restored',
        sameInventory(restoreComparison),
        sameInventory(restoreComparison)
          ? 'holds exactly what the update made of the same data'
          : restoreComparison
              .filter((c) => c.error !== null || c.missing.length + c.added.length > 0)
              .map(
                (c) =>
                  `${c.list}: ${c.error ?? `missing ${c.missing.join(', ') || '–'}, added ${c.added.join(', ') || '–'}`}`,
              )
              .join('; '),
      );
    });
    await stop(updated);

    // 4. The speech settings.
    await step('speech settings', () => speechUpdate(oldBinary, newBinary, out, src, previous));

    // 5. Series and race evenings.
    await step('series and race evenings', () =>
      raceDayUpdate(newBinary, raceDayData, raceDays, openEvening),
    );

    // 6. A real backup.
    if (args.backup !== null) {
      await step('real backup', () => realBackup(newBinary, resolve(args.backup!), out));
    }

    // 7. The way back.
    const wayBack = join(out, 'data-way-back');
    cpSync(newData, wayBack, { recursive: true, preserveTimestamps: true });
    const back = await tryStart(oldBinary, wayBack, src);
    note(
      `${previous} on the updated data`,
      null,
      back.answered
        ? 'starts and answers'
        : `does not start (exit code ${back.exitCode}): ${lastError(back.output)}`,
    );
    // Each in a data folder of its own: the previous version may not read
    // the profiles in the updated one.
    if (existsSync(currentBackupFile)) {
      await wayBackNote(`${previous} restoring a backup of this version`, async () => {
        const fresh = join(out, 'data-way-back-restore');
        return restoredIn(oldBinary, fresh, src, currentBackupFile, async () => 'restores it');
      });
    }
    if (backups.length > 0) {
      await wayBackNote(`${previous} restoring the backup before the update`, async () => {
        const fresh = join(out, 'data-way-back-before-update');
        const file = join(newData, 'backups', backups[0]);
        return restoredIn(oldBinary, fresh, src, file, async (api) => {
          await logIn(api, adminName, password);
          const compared = compareInventories(atBackup.keys, (await inventory(api)).keys);
          return sameInventory(compared)
            ? 'restores it in a fresh data folder, and holds what it held'
            : 'restores it, but holds something else';
        });
      });
    }
  } catch (error) {
    note('update test', false, error instanceof Error ? error.message : String(error));
  } finally {
    for (const server of running) server.kill('SIGKILL');
    running.clear();
    if (ownSrc && !args.keep && existsSync(src)) {
      spawnSync('git', ['worktree', 'remove', '--force', src], { cwd: repoDir });
    }
    finish();
  }
  console.log(
    `\nUpdate test ${passed(report) ? 'passed' : 'FAILED'}; report in ${out}/update-test.md`,
  );
  if (!passed(report)) process.exitCode = 1;
}

/** Restores the backup `file` in `binary` on the new data folder `dataDir`:
 * what `then` says of it, or why it is refused. */
async function restoredIn(
  binary: string,
  dataDir: string,
  cwd: string,
  file: string,
  then: (api: APIRequestContext) => Promise<string>,
): Promise<string> {
  mkdirSync(dataDir);
  const service = await start(binary, dataDir, cwd);
  try {
    await setUpAdministrator(service.api, adminName, password);
    const response = await service.api.post('/api/backup/restore', {
      headers: { 'Content-Type': 'application/zip' },
      data: readFileSync(file),
    });
    if (response.ok()) return await then(service.api);
    return `refuses it: ${response.status()} ${(await response.text()).slice(0, 300)}`;
  } finally {
    await stop(service);
  }
}

const itemsCount = (body: unknown) => keysOf(body).length;

/** Updates an installation with the former speech settings for each choice
 * of who speaks, and saves what this version makes of them, unchanged; then
 * notes what the previous version reads of that. Files that are never run
 * stand in for Piper, eSpeak NG and the voices. */
async function speechUpdate(
  oldBinary: string,
  newBinary: string,
  out: string,
  src: string,
  previous: string,
) {
  const path = '/api/settings/speech';
  const programs = join(out, 'speech-programs');
  mkdirSync(programs);
  const found = { SLOTPILOT_PIPER: 'piper', SLOTPILOT_ESPEAK: 'espeak-ng' };
  const before = pick(process.env, Object.keys(found));
  for (const [variable, name] of Object.entries(found)) {
    writeFileSync(join(programs, name), '');
    process.env[variable] = join(programs, name);
  }
  const problems: string[] = [];
  const wayBack: string[] = [];
  try {
    for (const output of formerOutputs) {
      const oldData = join(out, `data-speech-${output}-previous`);
      const model = (language: keyof typeof speechVoices) =>
        join(oldData, 'voices', language, `${speechVoices[language]}.onnx`);
      const voices = [model('de'), model('fr')];
      for (const file of voices) {
        mkdirSync(dirname(file), { recursive: true });
        writeFileSync(file, 'no model');
        writeFileSync(`${file}.json`, '{}');
      }
      const old = await start(oldBinary, oldData, src);
      await setUpAdministrator(old.api, adminName, password);
      const { engines: _engines, ...settings } = await call<Record<string, unknown>>(
        old.api,
        'GET',
        path,
      );
      if (!('output' in settings)) {
        await stop(old);
        note('speech settings', null, `${previous} has the table already`);
        return;
      }
      await call(old.api, 'PUT', path, { ...settings, ...formerSpeech, output });
      await stop(old);
      rmSync(model('fr'));
      rmSync(`${model('fr')}.json`);

      const newData = join(out, `data-speech-${output}`);
      cpSync(oldData, newData, { recursive: true, preserveTimestamps: true });
      const updated = await start(newBinary, newData);
      await logIn(updated.api, adminName, password);
      const {
        engines: _found,
        paused: _paused,
        ...table
      } = await call<Record<string, unknown>>(updated.api, 'GET', path);
      const saved = await call(updated.api, 'PUT', path, table);
      await stop(updated);
      for (const [when, after] of Object.entries({ read: table, saved })) {
        const problem = speechProblem(output, after);
        if (problem !== null) problems.push(`${when}, ${problem}`);
      }

      const backData = join(out, `data-speech-${output}-way-back`);
      cpSync(newData, backData, { recursive: true, preserveTimestamps: true });
      try {
        const back = await start(oldBinary, backData, src);
        await logIn(back.api, adminName, password);
        const read = await call<Record<string, unknown>>(back.api, 'GET', path);
        await stop(back);
        const kept = Object.keys(formerSpeech).filter(
          (field) =>
            JSON.stringify(read[field]) ===
            JSON.stringify(formerSpeech[field as keyof typeof formerSpeech]),
        );
        wayBack.push(`${output}: output ${String(read.output)}, kept ${kept.join(', ')}`);
      } catch (error) {
        const said = error instanceof Error ? error.message : String(error);
        wayBack.push(`${output}: does not start: ${lastError(said)}`);
      }
    }
  } finally {
    for (const variable of Object.keys(found)) delete process.env[variable];
    Object.assign(process.env, before);
  }
  note(
    'speech settings',
    problems.length === 0,
    problems.length === 0
      ? `the table fits each former choice (${formerOutputs.join(', ')})`
      : problems.join('; '),
  );
  note(`${previous} on speech settings saved by this version`, null, wayBack.join('; '));
}

/** Restores `file` in this version on a fresh data folder, gives its first
 * administrator a new password with `reset-password` and lists what it
 * holds. */
async function realBackup(binary: string, file: string, out: string) {
  const dataDir = join(out, 'data-real-backup');
  mkdirSync(dataDir);
  const service = await start(binary, dataDir);
  await setUpAdministrator(service.api, 'update-test', password);
  const response = await service.api.post('/api/backup/restore', {
    headers: { 'Content-Type': 'application/zip' },
    data: readFileSync(file),
  });
  if (!response.ok()) {
    await stop(service);
    fail(`restoring ${file}: ${response.status()} ${await response.text()}`);
  }
  await stop(service);
  const { DatabaseSync } = await import('node:sqlite');
  const db = new DatabaseSync(join(dataDir, 'slotpilot.db'), { readOnly: true });
  const admin = db
    .prepare(`SELECT name FROM users WHERE role = 'admin' ORDER BY id LIMIT 1`)
    .get() as { name: string } | undefined;
  db.close();
  if (admin === undefined) fail('the restored database has no administrator');
  const reset = spawnSync(binary, ['reset-password', admin.name], {
    env: { ...process.env, SLOTPILOT_DATA_DIR: dataDir },
    encoding: 'utf8',
  });
  const newPassword = /New password for .*?: (\S+)/.exec(reset.stdout)?.[1];
  if (newPassword === undefined) fail(`reset-password: ${reset.stderr || reset.stdout}`);
  const again = await start(binary, dataDir);
  await logIn(again.api, admin.name, newPassword);
  const found = (await inventory(again.api)).keys;
  const badTracks = await unreadable(again.api, 'tracks', keysIn(found, 'tracks'));
  const badRaces = await unreadable(again.api, 'races', keysIn(found, 'races'));
  await stop(again);
  const counts = Object.entries(found)
    .map(([list, keys]) => `${list} ${Array.isArray(keys) ? keys.length : `error ${keys.error}`}`)
    .join(', ');
  const errors = Object.values(found).filter((keys) => !Array.isArray(keys)).length;
  note(
    'real backup',
    errors + badTracks.length + badRaces.length === 0,
    `restored; ${counts}${badTracks.length + badRaces.length > 0 ? `; unreadable profiles: ${[...badTracks, ...badRaces].join(', ')}` : ''}`,
  );
}

main().catch((error: unknown) => {
  for (const server of running) server.kill('SIGKILL');
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
