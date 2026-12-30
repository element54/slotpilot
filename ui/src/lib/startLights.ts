// The start lights as the service reports them: counting down to a start
// or resume in the start mode of the occasion, green after the start,
// yellow during a pause, and the lanes of a false start.

import type { MessageKey, Params } from './i18n';
import type { Lane, RaceStatus, Ready, Snapshot, Standing, StartLights } from './protocol';
import { readyState, type ReadyState } from './ready';

/** Whether the lights count down to a start or resume, also while they
 * are dark (a drag hold, a Le Mans start getting ready). */
export function isCountingDown(lights: StartLights | null): boolean {
  return lights?.counting ?? false;
}

/** A tone of the start lights: `step` for each step of a countdown, `go`
 * for the start, `le_mans` for the loud signal of a Le Mans start. */
export type LightsTone = 'step' | 'go' | 'le_mans';

/** The tone a display plays when the lights change from `before` to
 * `now`: `step` when the countdown reached a further step (a red light, a
 * traffic light's step, an amber), the start's tone when it ended in green
 * or race control started at once, else `null`. A display that joins
 * while green shows passes `before` only once it had a snapshot. */
export function lightsTone(before: StartLights | null, now: StartLights | null): LightsTone | null {
  const stepBefore = before?.counting === true ? before.step : 0;
  if (now?.counting === true && now.step > stepBefore) return 'step';
  if (now?.green !== true || before?.green === true) return null;
  if (before?.counting === true || now.mode === 'race_control') {
    return now.mode === 'le_mans' ? 'le_mans' : 'go';
  }
  return null;
}

/** How a race view shows the lights: big over the whole screen while
 * they count down and while green shows, small at the top while yellow
 * shows during a pause, so the standings stay readable. */
export function lightsSize(lights: StartLights): 'large' | 'compact' {
  return lights.yellow ? 'compact' : 'large';
}

/** Whether a start or resume is under way for a race view: the lights lie
 * large over it, from the countdown until the green is off, also on a display
 * that does not show them. */
export function startUnderWay(lights: StartLights | null | undefined): boolean {
  return lights != null && lampsShown(lights) !== null && lightsSize(lights) === 'large';
}

/** A lamp on the screen: lit in a colour, or `pause` for the yellow of a
 * pause, which flashes. */
export type Lamp = 'off' | 'red' | 'yellow' | 'green' | 'pause';

/** The lamps a screen draws for the start mode: */
export type LampsShown =
  /** five pods of five-light start lights, both lamps of a pod alike; */
  | { kind: 'f1'; pods: Lamp[] }
  /** a traffic light, red at the top; */
  | { kind: 'traffic_light'; red: Lamp; yellow: Lamp; green: Lamp }
  /** a drag tree: three ambers from the top, green, red at the bottom; */
  | { kind: 'drag_tree'; ambers: Lamp[]; green: Lamp; red: Lamp }
  /** one lamp for a start by race control and a Le Mans start; */
  | { kind: 'single'; lamp: Lamp }
  /** "Ready" while the drivers of a Le Mans start get ready. */
  | { kind: 'ready' };

/** The five-light start lights' pods. */
const PODS = 5;
/** A drag tree's ambers. */
const AMBERS = 3;

/** What the screen draws for the lights, in the start mode they show, or
 * `null` when nothing is lit and nothing counts down: then only the lanes
 * of a false start show red (`laneStart`), e.g. for a while after a start
 * was called off. */
export function lampsShown(lights: StartLights): LampsShown | null {
  const { mode, counting, green, yellow } = lights;
  if (!counting && !green && !yellow && lights.red === 0 && lights.ambers === 0) return null;
  const lit = (on: boolean, colour: Lamp): Lamp => (on ? colour : 'off');
  // Green after the start, else the yellow of a pause.
  const plain: Lamp = green ? 'green' : yellow ? 'pause' : 'off';
  switch (mode) {
    case 'f1':
      return {
        kind: 'f1',
        pods: Array.from({ length: PODS }, (_, pod) => (pod < lights.red ? 'red' : plain)),
      };
    case 'traffic_light':
      return {
        kind: 'traffic_light',
        red: lit(lights.red > 0, 'red'),
        yellow: yellow ? 'pause' : lit((lights.ambers & 1) !== 0, 'yellow'),
        green: lit(green, 'green'),
      };
    case 'drag_sportsman':
    case 'drag_pro':
      return {
        kind: 'drag_tree',
        ambers: Array.from({ length: AMBERS }, (_, amber) =>
          yellow ? 'pause' : lit((lights.ambers & (1 << amber)) !== 0, 'yellow'),
        ),
        green: lit(green, 'green'),
        red: lit(lights.red > 0, 'red'),
      };
    case 'le_mans':
      if (counting) return { kind: 'ready' };
      return { kind: 'single', lamp: plain };
    case 'race_control':
      return { kind: 'single', lamp: plain };
  }
}

/** The lamps of the start mode `mode` with none lit, for a screen that
 * shows the lights while they are dark too (the block `start-lights`): the
 * five pods of five-light start lights, a traffic light, a drag tree, or the
 * one lamp of a start by race control and of a Le Mans start. */
export function darkLamps(mode: StartLights['mode']): LampsShown {
  switch (mode) {
    case 'f1':
      return { kind: 'f1', pods: Array.from({ length: PODS }, (): Lamp => 'off') };
    case 'traffic_light':
      return { kind: 'traffic_light', red: 'off', yellow: 'off', green: 'off' };
    case 'drag_sportsman':
    case 'drag_pro':
      return {
        kind: 'drag_tree',
        ambers: Array.from({ length: AMBERS }, (): Lamp => 'off'),
        green: 'off',
        red: 'off',
      };
    case 'le_mans':
    case 'race_control':
      return { kind: 'single', lamp: 'off' };
  }
}

/** The text that names what the lights show, for screen readers. */
export function lightsLabel(lights: StartLights): { key: MessageKey; params?: Params } {
  const drag = lights.mode === 'drag_sportsman' || lights.mode === 'drag_pro';
  if (lights.green) return { key: 'lights.go' };
  if (lights.yellow) return { key: 'lights.paused' };
  if (drag && lights.red > 0) return { key: 'lights.false_start' };
  if (!lights.counting) return { key: 'lights.label' };
  switch (lights.mode) {
    case 'f1':
      return lights.red > 0
        ? { key: 'lights.countdown', params: { red: lights.red } }
        : { key: 'lights.wait' };
    case 'traffic_light':
      if (lights.red === 0) return { key: 'lights.wait' };
      return {
        key: (lights.ambers & 1) !== 0 ? 'lights.traffic_red_yellow' : 'lights.traffic_red',
      };
    case 'drag_sportsman':
    case 'drag_pro': {
      const lit = [0, 1, 2].filter((amber) => (lights.ambers & (1 << amber)) !== 0);
      if (lit.length === 0) return { key: 'lights.wait' };
      if (lit.length === AMBERS) return { key: 'lights.ambers' };
      return { key: 'lights.amber', params: { number: lit[0] + 1 } };
    }
    case 'le_mans':
      return { key: 'lights.ready' };
    case 'race_control':
      return { key: 'lights.wait' };
  }
}

/** How long a lane's start mark shows a driver's reaction from when they
 * reacted, in ms of the race clock. */
export const REACTION_SHOWN_MS = 5_000;

/** A driver's reaction at the start: its time in ms and whether it is
 * the best of the standings. */
export interface LaneReaction {
  ms: number;
  best: boolean;
}

/** What a lane's start mark shows: red for a false start on the lane, in
 * a pursuit race the running time left until the lane's own green (in
 * ms), the driver's reaction for a few seconds after it, and before a
 * race's first start that asks who is ready (the track's ready buttons),
 * whether the lane is. The mark shows them in this order, one at a time; a further
 * state of a lane's start goes here too. */
export interface LaneStart {
  falseStart: boolean;
  greenInMs: number | null;
  reaction: LaneReaction | null;
  /** Only while the lane is asked whether it is ready, in setup. */
  ready?: ReadyState;
}

/** The lanes of the track as `laneStart` and `laneCountdownTones` read
 * them: by track lane, counting from 0. */
interface LaneCountdowns {
  track: { lanes: readonly Pick<Lane, 'green_in_ms'>[] };
}

/** What `laneStart` reads of a snapshot. */
export interface LaneStartSource extends LaneCountdowns {
  start_lights: StartLights | null;
  /** Where the run stands: the ready marks show in setup only. */
  state: RaceStatus;
  /** The race clock of the run, the heat or the qualifying run. */
  elapsed_ms: number;
  standings: readonly Pick<Standing, 'lane' | 'reaction_ms' | 'best_reaction' | 'reaction_at_ms'>[];
  /** Who is asked to be ready before the next start, and who is. */
  ready?: Ready | null;
}

/** The running time left until the own green of track lane `lane` in a
 * pursuit race, in ms; `null` for a lane that has it, started with the
 * first green or races in any other run. */
function greenIn(source: LaneCountdowns, lane: number): number | null {
  return source.track.lanes[lane]?.green_in_ms ?? null;
}

/** The time left until a lane's own green as its start mark writes it:
 * seconds with tenths, rounded up so it never shows 0.0 before the green,
 * `3.2`; from a minute with the minutes, `1:05.3`. */
export function formatGreenIn(ms: number): string {
  const tenths = Math.ceil(ms / 100);
  const minutes = Math.floor(tenths / 600);
  const seconds = (tenths % 600) / 10;
  if (minutes === 0) return seconds.toFixed(1);
  return `${minutes}:${seconds.toFixed(1).padStart(4, '0')}`;
}

/** The reaction of the driver on track lane `lane` (0-based) while it is
 * shown: from when they reacted for `REACTION_SHOWN_MS` of the race clock.
 * Only the drivers of the latest start have a time they reacted. */
function laneReaction(source: LaneStartSource, lane: number): LaneReaction | null {
  const standing = source.standings.find((entry) => entry.lane === lane);
  const ms = standing?.reaction_ms;
  const at = standing?.reaction_at_ms;
  if (ms === undefined || at === undefined) return null;
  const since = source.elapsed_ms - at;
  if (since < 0 || since >= REACTION_SHOWN_MS) return null;
  return { ms, best: standing?.best_reaction === true };
}

/** The start mark of the track lane `lane` (0-based), in a qualifying of
 * the driver whose lane it is, or `null` for none.
 * Who is ready shows only in setup, before a race's first start: between
 * heats the views still show the heat driven last until the countdown
 * calls up the next, whose drivers are the ones asked, so there only race
 * control lists them (the views announce when everyone is ready). */
export function laneStart(
  source: LaneStartSource | null | undefined,
  lane: number,
): LaneStart | null {
  if (!source) return null;
  const lights = source.start_lights;
  const early = lights?.false_start_rows ?? lights?.false_starts;
  const falseStart = early?.includes(lane) ?? false;
  const greenInMs = greenIn(source, lane);
  const reaction = laneReaction(source, lane);
  if (!falseStart && greenInMs === null && reaction === null) {
    const ready = source.state === 'setup' ? readyState(source.ready, lane) : null;
    return ready === null ? null : { falseStart, greenInMs, reaction, ready };
  }
  return { falseStart, greenInMs, reaction };
}

/** Race control's start mark of the track lane `lane` (0-based) in its
 * standings: only the countdown to the lane's own green in a pursuit race,
 * the same mark as in the race views; `null` for none. False starts and
 * the best start reach the page as notices of their announcements. */
export function laneCountdown(
  source: LaneCountdowns | null | undefined,
  lane: number,
): LaneStart | null {
  if (!source) return null;
  const greenInMs = greenIn(source, lane);
  return greenInMs === null ? null : { falseStart: false, greenInMs, reaction: null };
}

/** The last seconds of a lane's countdown to its own green that beep. */
const BEEPED_SECONDS = 3;

/** What `laneCountdownTones` reads of a snapshot. */
export type LaneCountdownSource = Pick<Snapshot, 'state'> & LaneCountdowns;

/** The tones of the lanes' own countdowns in a pursuit race when the
 * snapshot changes from `before` to `now`, for the track lanes `lanes`
 * (counting from 0) a view shows: `step` when a lane's countdown reaches
 * one of its last 3 s (shown rounded up: 3, 2, 1), once per second and
 * lane, also for a countdown that starts within them; `go` when a lane in
 * its last seconds got its green while the run goes on. A pause holds the
 * countdowns, so it beeps nothing; nothing without a snapshot before, as
 * for a view that joins. In lane order, one tone per lane. */
export function laneCountdownTones(
  before: LaneCountdownSource | null,
  now: LaneCountdownSource,
  lanes: readonly number[],
): LightsTone[] {
  if (before === null) return [];
  const second = (ms: number | null) => (ms === null ? null : Math.ceil(ms / 1_000));
  return lanes.flatMap((lane): LightsTone[] => {
    const was = second(greenIn(before, lane));
    const is = second(greenIn(now, lane));
    if (is === null) {
      const green = was !== null && was <= BEEPED_SECONDS && now.state === 'running';
      return green ? ['go'] : [];
    }
    return is <= BEEPED_SECONDS && (was === null || is < was) ? ['step'] : [];
  });
}

/** What `StartTones` reads of a snapshot. */
export type StartTonesSource = LaneCountdownSource & Pick<Snapshot, 'start_lights'>;

/** The tones of the start a display plays as its snapshots come: of the
 * lights (`lightsTone`) and of the shown lanes' own countdowns
 * (`laneCountdownTones`), each against the snapshot before, tones alike
 * once. Nothing for the first snapshot (a display that joins while green
 * shows stays silent), nor for the first after `forget`, which the display
 * calls when its connection is lost: compared with the state from before,
 * that snapshot would play a late start. */
export class StartTones {
  /** The lights of the snapshot before; `undefined`: none seen. */
  #lights: StartLights | null | undefined = undefined;
  #lanes: LaneCountdownSource | null = null;

  /** The tones to play for `snapshot`, for the track lanes `lanes`. */
  next(snapshot: StartTonesSource, lanes: readonly number[]): Set<LightsTone> {
    const lights = snapshot.start_lights ?? null;
    const tone = this.#lights === undefined ? null : lightsTone(this.#lights, lights);
    const laneTones = laneCountdownTones(this.#lanes, snapshot, lanes);
    this.#lights = lights;
    this.#lanes = snapshot;
    return new Set([...(tone === null ? [] : [tone]), ...laneTones]);
  }

  /** Forgets the snapshot before: the next counts as the first. */
  forget(): void {
    this.#lights = undefined;
    this.#lanes = null;
  }
}
