import { describe, expect, it } from 'vitest';
import { CHART_LAPS, chartX, followLaps, lapChart, linePath } from './lapChart';
import { standing } from './testing';

const laps = (lane: number, count: number, recent: number[]) =>
  standing(lane, count, { recent_laps_ms: recent, timed_laps: count });

describe('the laps the block lap-chart has seen', () => {
  it('starts from the laps the snapshot carries', () => {
    expect(followLaps({}, [laps(0, 3, [5_000, 5_100, 4_900]), laps(1, 0, [])])).toEqual({
      0: { first: 1, times: [5_000, 5_100, 4_900] },
    });
  });

  it('adds the laps of each snapshot, the newer taking the place of the same laps', () => {
    let history = followLaps({}, [laps(0, 2, [5_000, 5_100])]);
    history = followLaps(history, [laps(0, 3, [5_000, 5_050, 4_900])]);
    expect(history[0]).toEqual({ first: 1, times: [5_000, 5_050, 4_900] });
    // A snapshot of the same lap again changes nothing.
    expect(followLaps(history, [laps(0, 3, [5_050, 4_900])])[0]).toEqual(history[0]);
  });

  it('leaves a gap for a lap whose time does not count', () => {
    const history = followLaps({}, [
      { ...laps(0, 4, [1_000, 5_000, 5_100]), laps_off_pace: [1, 2] },
    ]);
    expect(history[0]).toEqual({ first: 2, times: [null, 5_000, 5_100] });
    const chart = lapChart(history, [0])!;
    expect(chart.lines[0].seconds).toEqual([null, 5, 5.1]);
    expect(chart.scale.min).toBeGreaterThan(4);
  });

  it('keeps a lane whose snapshot carries no laps, and forgets one without laps', () => {
    const history = followLaps({}, [laps(0, 2, [5_000, 5_100])]);
    expect(followLaps(history, [laps(0, 2, [])])[0]).toEqual(history[0]);
    expect(followLaps(history, [laps(0, 0, [])])).toEqual({});
  });

  it('starts again when the laps went back or some were missed', () => {
    const history = followLaps({}, [laps(0, 4, [5_000, 5_100, 4_900, 5_000])]);
    expect(followLaps(history, [laps(0, 2, [6_000, 6_100])])[0]).toEqual({
      first: 1,
      times: [6_000, 6_100],
    });
    expect(followLaps(history, [laps(0, 12, [4_000, 4_100])])[0]).toEqual({
      first: 11,
      times: [4_000, 4_100],
    });
  });

  it('follows the timed laps, not the laps counted after penalties and corrections', () => {
    const times = (from: number, to: number) =>
      Array.from({ length: to - from + 1 }, (_, index) => 5_000 + from + index);
    let history = {};
    for (let lap = 1; lap <= 10; lap += 1) {
      history = followLaps(history, [laps(0, lap, times(Math.max(1, lap - 5), lap))]);
    }
    const seen = { 0: { first: 1, times: times(1, 10) } };
    expect(history).toEqual(seen);
    // A penalty of a lap: 9 laps count, 10 are timed.
    const penalised = standing(0, 9, { timed_laps: 10, recent_laps_ms: times(5, 10) });
    expect(followLaps(history, [penalised])).toEqual(seen);
    // Two laps added by hand, without times: 12 laps count, 10 are timed.
    const added = standing(0, 12, { timed_laps: 10, recent_laps_ms: times(5, 10) });
    expect(followLaps(history, [added])).toEqual(seen);
    // The next lap after either goes on from lap 11.
    const next = standing(0, 13, { timed_laps: 11, recent_laps_ms: times(6, 11) });
    expect(followLaps(followLaps(history, [added]), [next])).toEqual({
      0: { first: 1, times: times(1, 11) },
    });
  });

  it('starts with the timed laps of a lane whose laps were all taken off', () => {
    const penalised = standing(0, 0, { timed_laps: 2, recent_laps_ms: [5_000, 5_100] });
    expect(followLaps({}, [penalised])).toEqual({ 0: { first: 1, times: [5_000, 5_100] } });
  });

  it(`keeps the latest ${CHART_LAPS} laps`, () => {
    let history = {};
    for (let lap = 1; lap <= CHART_LAPS + 5; lap += 1) {
      history = followLaps(history, [laps(0, lap, [5_000 + lap])]);
    }
    expect(history).toEqual({
      0: {
        first: 6,
        times: Array.from({ length: CHART_LAPS }, (_, index) => 5_006 + index),
      },
    });
  });
});

describe('the chart of the block lap-chart', () => {
  const history = {
    0: { first: 1, times: [5_000, 5_500, 4_800] },
    1: { first: 2, times: [5_200, 5_100, 5_000] },
    2: { first: 1, times: [9_000] },
  };

  it('has a line per lane shown, in lane order, over the laps of them all', () => {
    const chart = lapChart(history, [1, 0])!;
    expect(chart.from).toBe(1);
    expect(chart.to).toBe(4);
    expect(chart.lines).toEqual([
      { lane: 0, first: 1, seconds: [5, 5.5, 4.8] },
      { lane: 1, first: 2, seconds: [5.2, 5.1, 5] },
    ]);
    expect(chart.laps).toEqual([1, 2, 3, 4]);
    expect(chart.scale.min).toBeLessThanOrEqual(4.8);
    expect(chart.scale.max).toBeGreaterThanOrEqual(5.5);
    expect(chart.ticks[0]).toBe(chart.scale.max);
  });

  it('is none before the first lap', () => {
    expect(lapChart({}, [0])).toBeNull();
    expect(lapChart(history, [3])).toBeNull();
  });

  it(`shows the latest ${CHART_LAPS} laps of all`, () => {
    const long = {
      0: { first: 1, times: Array(10).fill(5_000) },
      1: { first: 20, times: Array(CHART_LAPS).fill(5_000) },
    };
    const chart = lapChart(long, [0, 1])!;
    expect(chart.from).toBe(20);
    expect(chart.to).toBe(CHART_LAPS + 19);
    expect(chart.lines.map((line) => line.lane)).toEqual([1]);
  });

  it('draws a line from its first lap on', () => {
    const chart = lapChart(history, [0, 1])!;
    expect(chartX(chart, 1, 300)).toBe(0);
    expect(chartX(chart, 4, 300)).toBe(300);
    const path = linePath(chart, chart.lines[1], 300, 100);
    expect(path.startsWith('M100 ')).toBe(true);
    expect(path.split('L')).toHaveLength(3);
  });
});
