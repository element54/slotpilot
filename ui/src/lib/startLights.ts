// The start lights as the service reports them: counting down to a start
// or resume in the start mode of the occasion, green after the start,
// yellow during a pause, and the lanes of a false start.

import type { MessageKey, Params } from './i18n';
import type { Standing, StartLights } from './protocol';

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

/** A lamp on the screen: lit in a colour, or `pause` for the yellow of a
 * pause, which flashes. */
export type Lamp = 'off' | 'red' | 'yellow' | 'green' | 'pause';

/** The lamps a screen draws for the start mode: */
export type LampsShown =
  /** five pods of Formula 1 lights, both lamps of a pod alike; */
  | { kind: 'f1'; pods: Lamp[] }
  /** a traffic light, red at the top; */
  | { kind: 'traffic_light'; red: Lamp; yellow: Lamp; green: Lamp }
  /** a drag tree: three ambers from the top, green, red at the bottom; */
  | { kind: 'drag_tree'; ambers: Lamp[]; green: Lamp; red: Lamp }
  /** one lamp for a start by race control and a Le Mans start; */
  | { kind: 'single'; lamp: Lamp }
  /** "Ready" while the drivers of a Le Mans start get ready. */
  | { kind: 'ready' };

/** The Formula 1 lights' pods. */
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

/** What a lane's start mark shows: red for a false start on the lane, and
 * the driver's reaction for a few seconds after it. The mark shows the
 * false start first; a further state of a lane's start goes here too. */
export interface LaneStart {
  falseStart: boolean;
  reaction: LaneReaction | null;
}

/** What `laneStart` reads of a snapshot. */
export interface LaneStartSource {
  start_lights: StartLights | null;
  /** The race clock of the run, the heat or the qualifying run. */
  elapsed_ms: number;
  standings: readonly Pick<Standing, 'lane' | 'reaction_ms' | 'best_reaction' | 'reaction_at_ms'>[];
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

/** The start mark of the track lane `lane` (0-based), or `null` for none. */
export function laneStart(
  source: LaneStartSource | null | undefined,
  lane: number,
): LaneStart | null {
  if (!source) return null;
  const falseStart = source.start_lights?.false_starts.includes(lane) ?? false;
  const reaction = laneReaction(source, lane);
  if (!falseStart && reaction === null) return null;
  return { falseStart, reaction };
}
