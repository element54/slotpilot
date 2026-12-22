// The pure parts of the soak run (`soak.ts`): its arguments, the plan of
// what happens when in the race, the numbers it keeps and the report.
// Tested with Vitest (`soak-lib.test.ts`); nothing here starts a service.

// ---------------------------------------------------------------------------
// Arguments

export interface SoakArgs {
  /** The folder for the data and the report, outside the repository. */
  out: string;
  /** How long the race runs on its clock, in minutes. */
  minutes: number;
  /** When the service is restarted, as a share of the race (0 to 1); null:
   * never. */
  restartAt: number | null;
  /** How the service ends for the restart: killed as in a crash, or
   * stopped. */
  restart: 'kill' | 'stop';
  /** How often memory and the database are measured, in seconds. */
  sampleS: number;
}

export const usage = `Usage: pnpm soak <out-folder> [options]

  --minutes <n>        how long the race runs (default 30; 120 before a release)
  --restart-at <0..1>  when the service restarts, as a share of the race (default 0.5)
  --no-restart         no restart
  --restart kill|stop  a crash (default) or an orderly stop
  --sample-s <n>       seconds between measurements (default 30)`;

/** The arguments after `node soak.ts`; throws with the usage on a mistake. */
export function parseArgs(argv: readonly string[]): SoakArgs {
  const args: SoakArgs = { out: '', minutes: 30, restartAt: 0.5, restart: 'kill', sampleS: 30 };
  const number = (option: string, value: string | undefined, low: number, high: number) => {
    const n = Number(value);
    if (value === undefined || !Number.isFinite(n) || n < low || n > high) {
      throw new Error(`${option} takes a number from ${low} to ${high}.\n\n${usage}`);
    }
    return n;
  };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    const value = argv[i + 1];
    if (arg === '--minutes') {
      args.minutes = number(arg, value, 1, 24 * 60);
      i++;
    } else if (arg === '--restart-at') {
      args.restartAt = number(arg, value, 0.05, 0.95);
      i++;
    } else if (arg === '--no-restart') {
      args.restartAt = null;
    } else if (arg === '--restart') {
      if (value !== 'kill' && value !== 'stop')
        throw new Error(`--restart takes kill or stop.\n\n${usage}`);
      args.restart = value;
      i++;
    } else if (arg === '--sample-s') {
      args.sampleS = number(arg, value, 1, 3600);
      i++;
    } else if (arg.startsWith('-')) {
      throw new Error(`Unknown option ${arg}.\n\n${usage}`);
    } else if (args.out === '') {
      args.out = arg;
    } else {
      throw new Error(`One output folder only, not also ${arg}.\n\n${usage}`);
    }
  }
  if (args.out === '') throw new Error(usage);
  return args;
}

// ---------------------------------------------------------------------------
// The plan

export type EventKind = 'rain' | 'dry' | 'chaos' | 'restart';

export interface PlannedEvent {
  /** When, in ms since the start of the race (wall clock while driving). */
  atMs: number;
  kind: EventKind;
}

/** What race control does in a race of `minutes`: rain called at a
 * quarter and dry again at 35 %, a chaos stop every 15 minutes from minute
 * 10 on (in a race under half an hour one, at 15 %), and the restart at
 * `restartAt`; in order of time. */
export function plan(minutes: number, restartAt: number | null): PlannedEvent[] {
  const total = minutes * 60_000;
  const events: PlannedEvent[] = [
    { atMs: Math.round(total * 0.25), kind: 'rain' },
    { atMs: Math.round(total * 0.35), kind: 'dry' },
  ];
  const every = 15 * 60_000;
  if (total < 2 * every) {
    events.push({ atMs: Math.round(total * 0.15), kind: 'chaos' });
  } else {
    for (let at = 10 * 60_000; at < total - 60_000; at += every) {
      events.push({ atMs: at, kind: 'chaos' });
    }
  }
  if (restartAt !== null) events.push({ atMs: Math.round(total * restartAt), kind: 'restart' });
  return events.sort((a, b) => a.atMs - b.atMs);
}

// ---------------------------------------------------------------------------
// Numbers

/** The `p`-th percentile (0 to 100) of `values`, by the nearest rank;
 * null for none. */
export function percentile(values: readonly number[], p: number): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const rank = Math.min(sorted.length, Math.max(1, Math.ceil((p / 100) * sorted.length)));
  return sorted[rank - 1];
}

/** The slope of the straight line through the points by least squares, in
 * y per x; null for fewer than two different x. */
export function slope(points: readonly { x: number; y: number }[]): number | null {
  const n = points.length;
  if (n < 2) return null;
  const mx = points.reduce((sum, p) => sum + p.x, 0) / n;
  const my = points.reduce((sum, p) => sum + p.y, 0) / n;
  const sxx = points.reduce((sum, p) => sum + (p.x - mx) ** 2, 0);
  if (sxx === 0) return null;
  return points.reduce((sum, p) => sum + (p.x - mx) * (p.y - my), 0) / sxx;
}

/** The resident memory in KiB from the text of `/proc/<pid>/status`. */
export function rssFromProcStatus(text: string): number | null {
  const match = /^VmRSS:\s+(\d+)\s+kB/m.exec(text);
  return match ? Number(match[1]) : null;
}

export interface Sample {
  /** ms since the start of the race. */
  atMs: number;
  /** Which run of the service (0 before the restart, 1 after). */
  service: number;
  rssKiB: number | null;
  /** The database with its WAL, in bytes. */
  databaseBytes: number;
  /** Entries in the journal of the run. */
  journalEntries: number | null;
}

export interface Recovery {
  kind: 'kill' | 'stop';
  /** From the end of the old service until the new one answered, in ms. */
  restartMs: number;
  offered: boolean;
  /** Lanes with fewer laps after the recovery than before. */
  lapsLost: { lane: number; before: number; after: number }[];
  error: string | null;
}

export interface SoakReport {
  version: string;
  minutes: number;
  passes: number;
  /** ms from sending a pass until a snapshot showed its lap. */
  latencies: number[];
  samples: Sample[];
  events: { atMs: number; kind: string; detail: string }[];
  recovery: Recovery | null;
  /** The saved result's laps per lane, or null if none was saved. */
  resultLaps: Record<string, number> | null;
  errors: string[];
}

export interface SoakSummary {
  ok: boolean;
  latency: { p50: number | null; p95: number | null; p99: number | null; max: number | null };
  /** Memory at the first and last sample of each run of the service, and
   * its growth per hour over the run after the restart (or the whole). */
  rss: { first: number | null; last: number | null; max: number | null; perHourKiB: number | null };
  database: { first: number; last: number; perHourBytes: number | null };
  journal: { max: number | null };
  problems: string[];
}

/** The numbers of a soak run and whether it went well: every lap shown,
 * no error, the restart offered and continued without a lap lost, a
 * result saved. Growth of memory is reported, not judged. */
export function summarize(report: SoakReport): SoakSummary {
  const lat = report.latencies;
  const rss = report.samples.map((s) => s.rssKiB).filter((v): v is number => v !== null);
  const lastRun = Math.max(0, ...report.samples.map((s) => s.service));
  const growth = (pick: (s: Sample) => number | null) =>
    slope(
      report.samples
        .filter((s) => s.service === lastRun && pick(s) !== null)
        .map((s) => ({ x: s.atMs / 3_600_000, y: pick(s)! })),
    );
  const problems = [...report.errors];
  if (report.recovery !== null) {
    if (!report.recovery.offered)
      problems.push('the interrupted race was not offered after the restart');
    if (report.recovery.lapsLost.length > 0) {
      problems.push(`laps lost in the recovery: ${JSON.stringify(report.recovery.lapsLost)}`);
    }
    if (report.recovery.error !== null) problems.push(`recovery: ${report.recovery.error}`);
  }
  if (report.resultLaps === null) problems.push('no result saved');
  const journal = report.samples
    .map((s) => s.journalEntries)
    .filter((v): v is number => v !== null);
  return {
    ok: problems.length === 0,
    latency: {
      p50: percentile(lat, 50),
      p95: percentile(lat, 95),
      p99: percentile(lat, 99),
      max: lat.length > 0 ? Math.max(...lat) : null,
    },
    rss: {
      first: rss[0] ?? null,
      last: rss.at(-1) ?? null,
      max: rss.length > 0 ? Math.max(...rss) : null,
      perHourKiB: growth((s) => s.rssKiB),
    },
    database: {
      first: report.samples[0]?.databaseBytes ?? 0,
      last: report.samples.at(-1)?.databaseBytes ?? 0,
      perHourBytes: growth((s) => s.databaseBytes),
    },
    journal: { max: journal.length > 0 ? Math.max(...journal) : null },
    problems,
  };
}

const show = (value: number | null, unit = '') =>
  value === null ? '–' : `${Math.round(value).toLocaleString('en')}${unit}`;

/** The report as Markdown. */
export function reportMarkdown(report: SoakReport, summary = summarize(report)): string {
  const lines = [
    `# Soak run: ${report.version}, ${report.minutes} min`,
    '',
    `Result: **${summary.ok ? 'passed' : 'FAILED'}**`,
    '',
    '| Measure | Value |',
    '|---|---|',
    `| Passes sent | ${report.passes} |`,
    `| Latency pass → snapshot p50 / p95 / p99 / max | ${show(summary.latency.p50, ' ms')} / ${show(summary.latency.p95, ' ms')} / ${show(summary.latency.p99, ' ms')} / ${show(summary.latency.max, ' ms')} |`,
    `| Memory first / last / max | ${show(summary.rss.first, ' KiB')} / ${show(summary.rss.last, ' KiB')} / ${show(summary.rss.max, ' KiB')} |`,
    `| Memory growth per hour (last run of the service) | ${show(summary.rss.perHourKiB, ' KiB')} |`,
    `| Database first / last | ${show(summary.database.first, ' B')} / ${show(summary.database.last, ' B')} |`,
    `| Database growth per hour | ${show(summary.database.perHourBytes, ' B')} |`,
    `| Journal entries, most | ${show(summary.journal.max)} |`,
    `| Restart | ${report.recovery === null ? 'none' : `${report.recovery.kind}, answered after ${show(report.recovery.restartMs, ' ms')}, offered: ${report.recovery.offered ? 'yes' : 'NO'}, laps lost: ${report.recovery.lapsLost.length}`} |`,
    `| Result laps | ${report.resultLaps === null ? 'none saved' : JSON.stringify(report.resultLaps)} |`,
    '',
  ];
  if (summary.problems.length > 0) {
    lines.push('## Problems', '', ...summary.problems.map((p) => `- ${p}`), '');
  }
  lines.push(
    '## Events',
    '',
    ...report.events.map((e) => `- ${(e.atMs / 60_000).toFixed(1)} min: ${e.kind} ${e.detail}`),
    '',
    '## Samples',
    '',
    '| min | service | memory KiB | database B | journal |',
    '|---|---|---|---|---|',
    ...report.samples.map(
      (s) =>
        `| ${(s.atMs / 60_000).toFixed(1)} | ${s.service} | ${s.rssKiB ?? '–'} | ${s.databaseBytes} | ${s.journalEntries ?? '–'} |`,
    ),
    '',
  );
  return lines.join('\n');
}
