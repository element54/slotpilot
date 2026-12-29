// The soak run of the check before a release (see "Before a release: the
// check" in `docs/development/releasing.md`): one long time race on the
// simulator, as an endurance race at the club would go. Run by hand, never
// in CI:
//
//   pnpm soak <out-folder> [--minutes 20] [--restart-at 0.5 | --no-restart]
//                          [--restart kill|stop] [--sample-s 30]
//
// It builds the service (or takes `SLOTPILOT_SERVER_BINARY`), starts it on
// a free port with a data folder in <out-folder>, and drives four cars in a
// time race with fuel, tire wear and random rain: each car stands at
// start/finish to refuel every 20 laps, race control calls rain and dry
// weather, presses chaos once (every 15 minutes in a race of half an hour
// or more) and resumes, and halfway the service is killed (or stopped) and
// started again on the same data folder, the interrupted race continued.
// Meanwhile it measures, every `--sample-s` seconds, the service's memory (Linux: `/proc/<pid>/status`,
// elsewhere `ps`), the size of the database with its WAL and the entries in
// the journal, and for every pass how long until a snapshot shows its lap.
//
// It writes `soak.json` and `soak.md` into <out-folder>, keeps the data
// folder there, stops the service and changes nothing in the repository.
// Exit code 1 if the race lost laps, was not offered after the restart,
// saved no result or the service failed.

import { spawnSync, type ChildProcess } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { request, type APIRequestContext } from 'playwright';
import {
  buildServer,
  call,
  command,
  fail,
  freePort,
  logIn,
  repoDir,
  setUpAdministrator,
  sleep,
  startServer,
  stopServer,
  waitForServer,
} from './service.ts';
import { cars, drivers, fourLanes, RaceWatch } from './race.ts';
import {
  parseArgs,
  plan,
  reportMarkdown,
  rssFromProcStatus,
  summarize,
  type Sample,
  type SoakReport,
} from './soak-lib.ts';
import { isInside, lapsByLane, lapsLost } from './update-test-lib.ts';

const adminName = 'admin';
const password = randomUUID();
/** Each car's lap time on the simulator, in ms. */
const paces = [3100, 3250, 3400, 3550];
/** Every how many laps a car stands at start/finish to refuel, and how
 * long. */
const refuelEvery = 20;
const refuelMs = 5000;

interface Service {
  server: ChildProcess;
  base: string;
  api: APIRequestContext;
  watch: RaceWatch;
}

async function startService(binary: string, dataDir: string): Promise<Service> {
  const port = await freePort();
  const base = `http://127.0.0.1:${port}`;
  const server = startServer(binary, port, dataDir);
  await waitForServer(base, server);
  const api = await request.newContext({ baseURL: base });
  return { server, base, api, watch: new RaceWatch(base, 'soak') };
}

async function endService(service: Service, how: 'kill' | 'stop') {
  service.watch.close();
  await service.api.dispose();
  if (how === 'kill') {
    const ended = new Promise((done) => service.server.once('exit', done));
    service.server.kill('SIGKILL');
    await ended;
  } else {
    await stopServer(service.server);
  }
}

/** The service's resident memory in KiB. */
function rssOf(pid: number | undefined): number | null {
  if (pid === undefined) return null;
  if (process.platform === 'linux') {
    try {
      return rssFromProcStatus(readFileSync(`/proc/${pid}/status`, 'utf8'));
    } catch {
      return null;
    }
  }
  const ps = spawnSync('ps', ['-o', 'rss=', '-p', String(pid)], { encoding: 'utf8' });
  const kib = Number(ps.stdout.trim());
  return ps.status === 0 && Number.isFinite(kib) ? kib : null;
}

function databaseBytes(dataDir: string): number {
  return ['slotpilot.db', 'slotpilot.db-wal']
    .map((file) => join(dataDir, file))
    .filter((file) => existsSync(file))
    .reduce((sum, file) => sum + statSync(file).size, 0);
}

/** The entries in the journal, read from the database beside the service
 * (read-only). */
async function journalEntries(dataDir: string): Promise<number | null> {
  try {
    const { DatabaseSync } = await import('node:sqlite');
    const db = new DatabaseSync(join(dataDir, 'slotpilot.db'), { readOnly: true });
    try {
      const row = db.prepare('SELECT count(*) AS n FROM journal').get() as { n: number };
      return Number(row.n);
    } finally {
      db.close();
    }
  } catch {
    return null;
  }
}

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
  const dataDir = join(out, 'data');
  mkdirSync(dataDir, { recursive: true });
  const version = spawnSync('git', ['rev-parse', '--short', 'HEAD'], {
    cwd: repoDir,
    encoding: 'utf8',
  }).stdout.trim();
  const binary = buildServer();

  const report: SoakReport = {
    version,
    minutes: args.minutes,
    passes: 0,
    latencies: [],
    samples: [],
    events: [],
    recovery: null,
    resultLaps: null,
    errors: [],
  };
  let service: Service | null = null;
  let serviceRun = 0;
  let raceStart = 0;
  const since = () => (raceStart === 0 ? 0 : Date.now() - raceStart);
  const event = (kind: string, detail = '') => {
    report.events.push({ atMs: since(), kind, detail });
    console.log(`${(since() / 60_000).toFixed(1)} min: ${kind} ${detail}`);
  };
  process.once('SIGINT', () => {
    service?.server.kill('SIGKILL');
    process.exit(130);
  });

  // Latency: from sending a pass until a snapshot shows its lap.
  const pending = new Map<number, { sent: number; laps: number }>();
  const watchLatency = (watch: RaceWatch) => {
    watch.onSnapshot = (snapshot) => {
      for (const standing of snapshot.standings) {
        const sent = pending.get(standing.lane);
        if (sent !== undefined && standing.laps > sent.laps) {
          report.latencies.push(Date.now() - sent.sent);
          pending.delete(standing.lane);
        }
      }
    };
  };

  let sampling = true;
  const sampler = (async () => {
    while (sampling) {
      // Read anew each time: the restart puts another service there.
      const current = service as Service | null;
      if (current !== null && raceStart !== 0) {
        const sample: Sample = {
          atMs: since(),
          service: serviceRun,
          rssKiB: rssOf(current.server.pid),
          databaseBytes: databaseBytes(dataDir),
          journalEntries: await journalEntries(dataDir),
        };
        report.samples.push(sample);
      }
      for (let waited = 0; sampling && waited < args.sampleS * 1000; waited += 250) {
        await sleep(250);
      }
    }
  })();

  try {
    service = await startService(binary, dataDir);
    let { api, watch } = service;
    watchLatency(watch);
    await setUpAdministrator(api, adminName, password);
    const track = (await call<{ id: string }>(api, 'POST', '/api/tracks', fourLanes)).id;
    const races = await call<{ id: string; profile: Record<string, unknown> }[]>(
      api,
      'GET',
      '/api/races',
    );
    const base = races.find((race) => race.id === 'laps-10')?.profile ?? {};
    const fuel = (base.fuel as Record<string, unknown> | undefined) ?? {};
    const race = (
      await call<{ id: string }>(api, 'POST', '/api/races', {
        ...base,
        name: 'Soak endurance',
        mode: { kind: 'time', duration_s: args.minutes * 60 },
        // Every driver finishes the lap under way (a new profile would wait
        // for race control to enter the metre laps).
        time_end: 'finish_lap',
        fuel: { ...fuel, consumption_per_lap: 4, refuel: { mode: 'rate', per_second: 25 } },
        tires: { wear_per_lap: 1, change_s: 3 },
        rain: {
          warning_s: 10,
          random: {
            average_dry_s: 900,
            average_rain_s: 120,
            shortest_rain_s: 60,
            shortest_dry_s: 60,
          },
        },
      })
    ).id;
    await command(api, { type: 'select_track', id: track });
    await command(api, { type: 'select_kind', kind: 'race' });
    await command(api, { type: 'select_race', id: race });
    for (const lane of [0, 1, 2, 3]) {
      const driver = await call<{ id: number }>(api, 'POST', '/api/drivers', drivers[lane]);
      const car = await call<{ id: number }>(api, 'POST', '/api/cars', cars[lane]);
      await command(api, {
        type: 'assign_lane',
        lane,
        driver: driver.id,
        car: car.id,
        team: null,
        co_drivers: [],
      });
    }
    await command(api, { type: 'start', name: 'Soak endurance' });
    const running = () =>
      watch.snapshot?.state === 'running' &&
      (watch.snapshot.start_lights === null || watch.snapshot.start_lights.red === 0);
    await watch.until('the start', running);
    raceStart = Date.now();
    event('start', `${args.minutes} min, binary ${binary}`);

    const events = plan(args.minutes, args.restartAt);
    const deadline = raceStart + args.minutes * 60_000 * 1.5 + 5 * 60_000;
    const lapsOf = (lane: number) =>
      watch.snapshot?.standings.find((standing) => standing.lane === lane)?.laps ?? 0;
    let next = paces.map((pace, lane) => Date.now() + pace + 400 + lane * 90);
    const passes = paces.map(() => 0);
    const leave = paces.map(() => 0);
    let seed = 11;
    const wobble = () => {
      seed = (seed * 16807) % 2147483647;
      return seed / 2147483647 - 0.5;
    };
    const restartTimes = () => {
      next = paces.map((pace, lane) => Date.now() + pace + lane * 90);
      leave.fill(0);
    };

    const ended = () => watch.snapshot?.state === 'over' || watch.snapshot?.state === 'metre_laps';
    while (!ended()) {
      if (Date.now() > deadline) fail('The race did not end in time.');
      if (service.server.exitCode !== null) fail('The service ended by itself.');
      const due = events[0];
      if (due !== undefined && since() >= due.atMs) {
        events.shift();
        if (due.kind === 'rain' || due.kind === 'dry') {
          await command(api, { type: 'weather', rain: due.kind === 'rain' });
          event(due.kind);
        } else if (due.kind === 'chaos') {
          await command(api, { type: 'sim_chaos' });
          await watch.until('the chaos pause', (s) => s.state === 'paused');
          event('chaos', 'paused');
          await sleep(3000);
          await command(api, { type: 'resume' });
          await watch.until('the race again', () => running());
          event('resume');
          restartTimes();
        } else {
          // The restart.
          await sleep(1500);
          const before = lapsByLane(watch.snapshot?.standings ?? []);
          event('restart', `${args.restart}, laps ${JSON.stringify(before)}`);
          await endService(service, args.restart);
          const ended = Date.now();
          serviceRun += 1;
          pending.clear();
          try {
            service = await startService(binary, dataDir);
          } catch (error) {
            service = null;
            throw error;
          }
          ({ api, watch } = service);
          watchLatency(watch);
          const restartMs = Date.now() - ended;
          await logIn(api, adminName, password);
          let offered = false;
          try {
            await watch.untilStatus('the recovery offer', (s) => s.recovery != null, 15_000);
            offered = true;
            await command(api, { type: 'recover_run' });
            await watch.until('the recovered race', (s) => s.state === 'paused');
            const after = lapsByLane(watch.snapshot?.standings ?? []);
            report.recovery = {
              kind: args.restart,
              restartMs,
              offered,
              lapsLost: lapsLost(before, after),
              error: null,
            };
            event('recovered', `laps ${JSON.stringify(after)}`);
            await command(api, { type: 'resume' });
            await watch.until('the race again', () => running());
            restartTimes();
          } catch (error) {
            report.recovery = {
              kind: args.restart,
              restartMs,
              offered,
              lapsLost: [],
              error: error instanceof Error ? error.message : String(error),
            };
            throw error;
          }
        }
        continue;
      }
      if (watch.snapshot?.state !== 'running') {
        await sleep(50);
        continue;
      }
      const now = Date.now();
      for (const [lane, pace] of paces.entries()) {
        if (leave[lane] !== 0 && now >= leave[lane]) {
          leave[lane] = 0;
          await command(api, { type: 'sim_leave', lane });
        }
        if (leave[lane] !== 0 || now < next[lane]) continue;
        passes[lane] += 1;
        report.passes += 1;
        next[lane] = now + pace + Math.round(wobble() * 400);
        pending.set(lane, { sent: Date.now(), laps: lapsOf(lane) });
        await command(api, { type: 'sim_pass', lane });
        if (passes[lane] % refuelEvery === 0) {
          leave[lane] = now + refuelMs;
          next[lane] += refuelMs;
        } else {
          await command(api, { type: 'sim_leave', lane });
        }
      }
      await sleep(20);
    }
    if (watch.snapshot?.state === 'metre_laps') {
      // Should the profile end with the metre lap after all: every car at 0.
      await command(api, { type: 'enter_metre_laps', marks: [] });
      await watch.until('the end', (s) => s.state === 'over');
    }
    event('over');
    await sleep(2000);
    const results = await call<{ id: number; kind: string }[]>(api, 'GET', '/api/results');
    if (results.some((result) => result.kind === 'race')) {
      report.resultLaps = lapsByLane(watch.snapshot?.standings ?? []);
    }
  } catch (error) {
    report.errors.push(error instanceof Error ? error.message : String(error));
  } finally {
    sampling = false;
    await sampler;
    if (service !== null) await endService(service, 'stop');
    const summary = summarize(report);
    writeFileSync(join(out, 'soak.json'), `${JSON.stringify({ ...report, summary }, null, 2)}\n`);
    writeFileSync(join(out, 'soak.md'), reportMarkdown(report, summary));
    console.log(`\nSoak run ${summary.ok ? 'passed' : 'FAILED'}; report in ${out}/soak.md`);
    if (!summary.ok) process.exitCode = 1;
  }
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  process.exit(1);
});
