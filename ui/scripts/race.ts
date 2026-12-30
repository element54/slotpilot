// What the scripts that drive races on the simulator share
// (`screenshots.ts`, `update-test.ts`, `soak.ts`): a four-lane track on the
// simulator with invented drivers and cars, following the race over the
// WebSocket, and driving the cars with `sim_pass`. Run under plain `node`,
// which strips the types, so nothing here imports from `src/`.

import type { APIRequestContext } from 'playwright';
import { command, fail, sleep } from './service.ts';

// ---------------------------------------------------------------------------
// What a race is driven with

/** Invented drivers, Mia the fastest on the simulator, Ben the slowest. */
export const drivers = [
  { first_name: 'Mia', last_name: 'Lindqvist', short_name: 'MLI' },
  { first_name: 'Jonas', last_name: 'Brandt', short_name: 'JBR' },
  { first_name: 'Elena', last_name: 'Ricci', short_name: 'ERI' },
  { first_name: 'Tom', last_name: 'Okafor', short_name: 'TOK' },
  { first_name: 'Sofia', last_name: 'Novak', short_name: 'SNO' },
  { first_name: 'Ben', last_name: 'Hartley', short_name: 'BHA' },
];

/** Invented cars, one for each of the first four drivers. */
export const cars = [
  { name: 'Blue Arrow', maker: 'Acme', model: 'GT3 Coupé', class: 'GT3', scale: 32 },
  { name: 'Red Comet', maker: 'Acme', model: 'LMP Prototype', class: 'LMP', scale: 32 },
  { name: 'Green Hornet', maker: 'Rapido', model: 'Touring 2000', class: 'Touring', scale: 32 },
  { name: 'Yellow Bolt', maker: 'Rapido', model: 'GT Sport', class: 'GT3', scale: 32 },
];

/** A track profile of four lanes on the simulator, "Club track". */
export const fourLanes = {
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

// ---------------------------------------------------------------------------
// The race over the WebSocket

export interface Standing {
  lane: number;
  laps: number;
  finished: boolean;
}
export interface Snapshot {
  state: 'setup' | 'running' | 'paused' | 'between_runs' | 'metre_laps' | 'over';
  start_lights: { red: number; green: boolean; yellow: boolean } | null;
  standings: Standing[];
  track: { lanes: { driver: { id: number } | null }[] };
}

/** Follows the race over the WebSocket, keeping the last snapshot and
 * status; `display` names it in the service's log. `onSnapshot` hears
 * every snapshot as it comes. */
export class RaceWatch {
  snapshot: Snapshot | null = null;
  status: Record<string, unknown> | null = null;
  onSnapshot: ((snapshot: Snapshot) => void) | null = null;
  readonly #socket: WebSocket;

  constructor(base: string, display = 'screenshots') {
    this.#socket = new WebSocket(`${base.replace(/^http/, 'ws')}/ws?display=${display}`);
    this.#socket.addEventListener('message', (event) => {
      const message = JSON.parse(String(event.data)) as { type: string } & Snapshot;
      if (message.type === 'snapshot') {
        this.snapshot = message;
        this.onSnapshot?.(message);
      } else if (message.type === 'status') {
        this.status = message as unknown as Record<string, unknown>;
      }
    });
  }

  /** Waits until `ready` holds for the last status. */
  async untilStatus(
    what: string,
    ready: (status: Record<string, unknown>) => boolean,
    timeoutMs = 60_000,
  ) {
    const end = Date.now() + timeoutMs;
    while (this.status === null || !ready(this.status)) {
      if (Date.now() > end) fail(`Timed out waiting for ${what}.`);
      await sleep(50);
    }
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
export interface Car {
  lane: number;
  lapMs: number;
  /** How far its lap times lie apart at most, in ms; 500 if missing. */
  wobbleMs?: number;
  /** How much longer the first lap takes, from the grid, in ms; about half
   * a second if missing. */
  gridMs?: number;
}

export interface DriveOptions {
  /** Whether the sensor bounces at the car's `pass`-th pass (a second
   * pass at once, which does not count). */
  bounce?: (lane: number, pass: number) => boolean;
  /** Whether the sensor misses the car's `pass`-th pass, so that lap and
   * the next become one. */
  miss?: (lane: number, pass: number) => boolean;
  /** Called after each pass with the lane's laps as the service counts
   * them. */
  onLap?: (lane: number, laps: number) => Promise<void>;
  /** How long the car stands on the sensor at its `pass`-th pass, in ms,
   * refuelling there; 0 or missing: it drives on. */
  stop?: (lane: number, pass: number) => number;
  /** Whether to stop driving now, checked between passes. */
  halt?: () => boolean;
}

/** Drives `cars` on the simulator once the lights are out, until each lane
 * has `laps` laps, the run is over or waits for its metre laps, or `halt`
 * says so. Lap times
 * vary a little around each car's own. */
export async function drive(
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
  const next = cars.map((car) => start + car.lapMs + (car.gridMs ?? 400 + car.lane * 90));
  const passes = cars.map(() => 0);
  /** When a car standing on the sensor drives on; 0 for none. */
  const leave = cars.map(() => 0);
  const pass = async (lane: number) => {
    await command(api, { type: 'sim_pass', lane });
    await command(api, { type: 'sim_leave', lane });
  };
  const ended = () => watch.snapshot?.state === 'over' || watch.snapshot?.state === 'metre_laps';
  while (!ended() && !options.halt?.() && cars.some((car) => lapsOf(car.lane) < laps)) {
    const now = Date.now();
    for (const [i, car] of cars.entries()) {
      if (leave[i] !== 0 && now >= leave[i]) {
        leave[i] = 0;
        await command(api, { type: 'sim_leave', lane: car.lane });
      }
      if (now < next[i] || lapsOf(car.lane) >= laps) continue;
      passes[i] += 1;
      next[i] = now + car.lapMs + Math.round(wobble() * (car.wobbleMs ?? 500));
      if (options.miss?.(car.lane, passes[i])) continue;
      const stand = options.stop?.(car.lane, passes[i]) ?? 0;
      if (stand > 0) {
        await command(api, { type: 'sim_pass', lane: car.lane });
        leave[i] = now + stand;
        next[i] += stand;
        continue;
      }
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
