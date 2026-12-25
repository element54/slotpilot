/// <reference types="node" />
import { describe, expect, it } from 'vitest';
import {
  parseArgs,
  percentile,
  plan,
  reportMarkdown,
  rssFromProcStatus,
  slope,
  summarize,
  type SoakReport,
} from './soak-lib.ts';

describe('the arguments of the soak run', () => {
  it('default to 20 minutes, as before a release, with a crash halfway', () => {
    expect(parseArgs(['out'])).toEqual({
      out: 'out',
      minutes: 20,
      restartAt: 0.5,
      restart: 'kill',
      sampleS: 30,
    });
  });

  it('take the options', () => {
    expect(
      parseArgs([
        '--minutes',
        '10',
        'out',
        '--restart-at',
        '0.3',
        '--restart',
        'stop',
        '--sample-s',
        '5',
      ]),
    ).toEqual({ out: 'out', minutes: 10, restartAt: 0.3, restart: 'stop', sampleS: 5 });
    expect(parseArgs(['out', '--no-restart']).restartAt).toBeNull();
  });

  it('refuse what they cannot use', () => {
    expect(() => parseArgs([])).toThrow(/Usage/);
    expect(() => parseArgs(['out', '--minutes', '0'])).toThrow(/--minutes/);
    expect(() => parseArgs(['out', '--minutes'])).toThrow(/--minutes/);
    expect(() => parseArgs(['out', '--restart-at', '1'])).toThrow(/--restart-at/);
    expect(() => parseArgs(['out', '--restart', 'reboot'])).toThrow(/kill or stop/);
    expect(() => parseArgs(['out', '--fast'])).toThrow(/Unknown option/);
    expect(() => parseArgs(['out', 'other'])).toThrow(/One output folder/);
  });
});

describe('the plan', () => {
  it('calls rain and dry, stops for chaos every 15 minutes and restarts, in order', () => {
    expect(plan(60, 0.5)).toEqual([
      { atMs: 600_000, kind: 'chaos' },
      { atMs: 900_000, kind: 'rain' },
      { atMs: 1_260_000, kind: 'dry' },
      { atMs: 1_500_000, kind: 'chaos' },
      { atMs: 1_800_000, kind: 'restart' },
      { atMs: 2_400_000, kind: 'chaos' },
      { atMs: 3_300_000, kind: 'chaos' },
    ]);
  });

  it('stops for chaos once in a short race, and restarts only if asked', () => {
    expect(plan(4, null)).toEqual([
      { atMs: 36_000, kind: 'chaos' },
      { atMs: 60_000, kind: 'rain' },
      { atMs: 84_000, kind: 'dry' },
    ]);
  });
});

describe('the numbers', () => {
  it('give percentiles by the nearest rank', () => {
    const values = [5, 1, 4, 2, 3, 10, 6, 7, 8, 9];
    expect(percentile(values, 50)).toBe(5);
    expect(percentile(values, 95)).toBe(10);
    expect(percentile(values, 0)).toBe(1);
    expect(percentile([], 50)).toBeNull();
  });

  it('give the slope of a line', () => {
    expect(
      slope([
        { x: 0, y: 1 },
        { x: 1, y: 3 },
        { x: 2, y: 5 },
      ]),
    ).toBe(2);
    expect(slope([{ x: 1, y: 1 }])).toBeNull();
    expect(
      slope([
        { x: 1, y: 1 },
        { x: 1, y: 2 },
      ]),
    ).toBeNull();
  });

  it('read the resident memory of a process', () => {
    expect(rssFromProcStatus('Name:\tslotpilot\nVmRSS:\t  123456 kB\nThreads: 9\n')).toBe(123456);
    expect(rssFromProcStatus('Name:\tx\n')).toBeNull();
  });
});

describe('the report', () => {
  const report: SoakReport = {
    version: '4d9baa0a',
    minutes: 60,
    passes: 3,
    latencies: [20, 30, 40],
    samples: [
      { atMs: 0, service: 0, rssKiB: 1000, databaseBytes: 100, journalEntries: 10 },
      { atMs: 1_800_000, service: 1, rssKiB: 900, databaseBytes: 200, journalEntries: 20 },
      { atMs: 3_600_000, service: 1, rssKiB: 1100, databaseBytes: 300, journalEntries: 30 },
    ],
    events: [{ atMs: 1_800_000, kind: 'restart', detail: 'kill' }],
    recovery: { kind: 'kill', restartMs: 900, offered: true, lapsLost: [], error: null },
    resultLaps: { '0': 900 },
    errors: [],
  };

  it('passes a run that kept every lap and saved its result', () => {
    const summary = summarize(report);
    expect(summary.ok).toBe(true);
    expect(summary.latency).toEqual({ p50: 30, p95: 40, p99: 40, max: 40 });
    expect(summary.rss).toEqual({ first: 1000, last: 1100, max: 1100, perHourKiB: 400 });
    expect(summary.database).toEqual({ first: 100, last: 300, perHourBytes: 200 });
    expect(summary.journal.max).toBe(30);
  });

  it('fails a run that lost laps, was not offered, saved nothing or had errors', () => {
    const summary = summarize({
      ...report,
      recovery: {
        ...report.recovery!,
        offered: false,
        lapsLost: [{ lane: 1, before: 5, after: 4 }],
      },
      resultLaps: null,
      errors: ['the service ended'],
    });
    expect(summary.ok).toBe(false);
    expect(summary.problems).toEqual([
      'the service ended',
      'the interrupted race was not offered after the restart',
      'laps lost in the recovery: [{"lane":1,"before":5,"after":4}]',
      'no result saved',
    ]);
  });

  it('is a Markdown page with the numbers, events and samples', () => {
    const page = reportMarkdown(report);
    expect(page).toContain('# Soak run: 4d9baa0a, 60 min');
    expect(page).toContain('Result: **passed**');
    expect(page).toContain(
      '| Latency pass → snapshot p50 / p95 / p99 / max | 30 ms / 40 ms / 40 ms / 40 ms |',
    );
    expect(page).toContain('- 30.0 min: restart kill');
    expect(page).toContain('| 60.0 | 1 | 1100 | 300 | 30 |');
  });
});
