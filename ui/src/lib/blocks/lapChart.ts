// The block `lap-chart`: the lap times of the lanes the display shows over
// the laps, a line per lane in its colour, as the analysis of a saved
// result draws them (lib/lapTimeChart.ts: the time axis from the fastest lap to
// the slowest that was not disturbed, in round steps). A snapshot carries
// only the latest laps (`Standing.recent_laps_ms`), so the block keeps the
// laps it has seen since it was shown (`followLaps`), at most the latest
// `CHART_LAPS`; it starts again with a new run, a replay going back or laps
// it missed. It counts the timed laps (`Standing.timed_laps`), not the laps
// after penalties and laps added by hand, so those shift no time.

import {
  lapTicks,
  lapX,
  pathOf,
  timesAtPace,
  timeScale,
  timeTicks,
  timeY,
  type ChartTime,
  type TimeScale,
} from '../lapTimeChart';
import type { FormDescription } from '../form/described';
import type { Standing } from '../protocol';
import { switchSetting } from './settings';

/** Its own settings: the axes with the times and the laps. */
export const lapChartSettings: FormDescription = [switchSetting('axes', 'blocks.lap_chart.axes')];

/** The most laps the chart shows, the latest. */
export const CHART_LAPS = 50;

/** The laps of a lane the chart has seen: from lap `first` on, in ms;
 * `null` for a lap off pace. */
export interface SeenLaps {
  first: number;
  times: ChartTime[];
}

/** The laps seen, by lane. */
export type LapHistory = Readonly<Record<number, SeenLaps>>;

/** The laps seen once the snapshot with `standings` came: the laps it
 * carries take the place of those seen of the same laps (a correction may
 * change them), and the latest `CHART_LAPS` are kept. A lane whose laps
 * went back (a new run, a replay going back) or that missed laps starts
 * again from the laps the snapshot carries; one without timed laps is
 * forgotten. */
export function followLaps(history: LapHistory, standings: readonly Standing[]): LapHistory {
  const next: Record<number, SeenLaps> = {};
  for (const { lane, timed_laps: laps, recent_laps_ms, laps_off_pace: offPace } of standings) {
    const seen = history[lane];
    const before = laps - recent_laps_ms.length;
    const recent = timesAtPace(
      recent_laps_ms,
      offPace?.map((lap) => lap - before),
    );
    if (laps === 0) continue;
    if (recent.length === 0) {
      if (seen) next[lane] = seen;
      continue;
    }
    const firstRecent = laps - recent.length + 1;
    const end = seen ? seen.first + seen.times.length : 0;
    const fresh = !seen || laps < end - 1 || firstRecent > end;
    const kept = fresh
      ? { first: firstRecent, times: [...recent] }
      : { first: seen.first, times: [...seen.times.slice(0, firstRecent - seen.first), ...recent] };
    const over = Math.max(0, kept.times.length - CHART_LAPS);
    next[lane] = { first: kept.first + over, times: kept.times.slice(over) };
  }
  return next;
}

/** A lane's line: its laps from `first` on, in seconds; a gap at `null`. */
export interface ChartLine {
  lane: number;
  first: number;
  seconds: ChartTime[];
}

/** What the chart draws: the laps from `from` to `to`, the lines of the
 * lanes shown in their order, and the time axis. */
export interface LapChart {
  from: number;
  to: number;
  lines: ChartLine[];
  scale: TimeScale;
  /** The seconds written at the time axis, slowest first. */
  ticks: number[];
  /** The laps written at the lap axis. */
  laps: number[];
}

/** The chart of the laps seen of `lanes`; `null` before the first. */
export function lapChart(history: LapHistory, lanes: readonly number[]): LapChart | null {
  const seen = [...lanes]
    .sort((a, b) => a - b)
    .flatMap((lane) => (history[lane] ? [{ lane, ...history[lane] }] : []));
  if (seen.length === 0) return null;
  const to = Math.max(...seen.map((each) => each.first + each.times.length - 1));
  const from = Math.max(Math.min(...seen.map((each) => each.first)), to - CHART_LAPS + 1);
  const lines = seen.flatMap(({ lane, first, times }) => {
    const skip = Math.max(0, from - first);
    const shown = times.slice(skip);
    return shown.length === 0
      ? []
      : [{ lane, first: first + skip, seconds: shown.map((ms) => ms && ms / 1_000) }];
  });
  const scale = timeScale(lines.map((line) => line.seconds));
  const count = to - from + 1;
  return {
    from,
    to,
    lines,
    scale,
    ticks: timeTicks(scale),
    laps: lapTicks(count).map((tick) => tick + from - 1),
  };
}

/** Where lap `lap` lies across a chart `width` wide. */
export function chartX(chart: LapChart, lap: number, width: number): number {
  return lapX(lap - chart.from + 1, chart.to - chart.from + 1, width);
}

/** An SVG path through `line` on a chart `width` × `height`. */
export function linePath(chart: LapChart, line: ChartLine, width: number, height: number): string {
  return pathOf(
    line.seconds,
    (index) => chartX(chart, line.first + index, width),
    (time) => timeY(time, chart.scale, height),
  );
}
