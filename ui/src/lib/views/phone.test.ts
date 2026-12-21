import { describe, expect, it } from 'vitest';
import type { DeviceStatus, Fuel, Snapshot } from '../protocol';
import { translate } from '../i18n';
import {
  fuelWarningKey,
  fuelWarnings,
  lanesChangeable,
  lanesToPick,
  phoneButtons,
  phoneLanes,
  rememberedLanes,
  toggleHeldBy,
} from './phone';
import type { ViewRow } from './standings';

function row(lane: number, fuel: Fuel | null): ViewRow {
  return {
    lane,
    position: lane + 1,
    laps: 3,
    last_lap_ms: null,
    best_lap_ms: null,
    finished: false,
    gap: null,
    interval: null,
    fastest: false,
    newBest: false,
    fuel,
    tires: null,
    penalty_ms: 0,
    laps_deducted: 0,
    disqualified: false,
    stop_and_go: null,
    pit_stops: 0,
    pit_stops_open: null,
    next_change: null,
    consistency: null,
    knocked_out: null,
    in_danger: false,
    metre_lap: null,
  };
}

const fuel = (percent: number, extra: Partial<Fuel> = {}): Fuel => ({
  percent,
  refuelling: false,
  low: percent <= 20,
  empty: percent === 0,
  laps_left: Math.ceil(percent / 10),
  low_level: 20,
  ...extra,
});

describe('phone view', () => {
  it('takes the lanes of the link, else the remembered ones, else asks', () => {
    expect(phoneLanes([1], 'all')).toEqual({ lanes: [1], fixed: true });
    expect(phoneLanes(null, '2,3')).toEqual({ lanes: [1, 2], fixed: false });
    expect(phoneLanes(null, 'all')).toEqual({ lanes: null, fixed: false });
    expect(phoneLanes(null, null)).toBe(null);
    expect(phoneLanes(null, 'nonsense')).toBe(null);
  });

  it('lets the driver choose again unless the link fixes the lanes', () => {
    expect(lanesChangeable(phoneLanes(null, '5,6'))).toBe(true);
    expect(lanesChangeable(phoneLanes(null, 'all'))).toBe(true);
    expect(lanesChangeable(phoneLanes([4], null))).toBe(false);
    expect(lanesChangeable(null)).toBe(false);
  });

  it('starts the choice with the chosen lanes the track has', () => {
    expect(lanesToPick(phoneLanes(null, '2,5,6'), 4)).toEqual([1]);
    expect(lanesToPick(phoneLanes(null, '5,6'), 4)).toEqual([]);
    expect(lanesToPick(phoneLanes(null, 'all'), 4)).toBe(null);
    expect(lanesToPick(null, 4)).toEqual([]);
  });

  it('remembers a choice as the link writes it', () => {
    expect(rememberedLanes([2, 0])).toBe('1,3');
    expect(rememberedLanes(null)).toBe('all');
  });

  it('warns about low and empty tanks that are not being filled', () => {
    const rows = [
      row(0, fuel(64)),
      row(1, fuel(14)),
      row(2, fuel(0)),
      row(3, fuel(10, { refuelling: true })),
      row(4, null),
    ];
    expect(fuelWarnings(rows)).toEqual([
      { lane: 1, empty: false },
      { lane: 2, empty: true },
    ]);
  });

  it('tells a driver where to refuel, and not to on a lane that does not', () => {
    expect(fuelWarningKey({ lane: 0, empty: false }, 'start_finish')).toBe('phone.fuel_low');
    expect(fuelWarningKey({ lane: 0, empty: true }, 'start_finish')).toBe('phone.fuel_empty');
    expect(fuelWarningKey({ lane: 0, empty: false }, 'sensor')).toBe('phone.fuel_low_sensor');
    expect(fuelWarningKey({ lane: 0, empty: true }, 'zone')).toBe('phone.fuel_empty_zone');
    expect(fuelWarningKey({ lane: 0, empty: true }, 'none')).toBe('phone.fuel_empty_none');
    expect(fuelWarningKey({ lane: 0, empty: false }, 'none')).toBe('phone.fuel_low_none');
  });

  it('offers chaos to everyone while something runs, pause and resume to race control', () => {
    expect(phoneButtons('running', null)).toEqual({ chaos: true, toggle: null });
    expect(phoneButtons('running', 'race_control')).toEqual({ chaos: true, toggle: 'pause' });
    expect(phoneButtons('paused', 'admin')).toEqual({ chaos: false, toggle: 'resume' });
    expect(phoneButtons('paused', null)).toEqual({ chaos: false, toggle: null });
    expect(phoneButtons('setup', 'admin')).toEqual({ chaos: false, toggle: null });
    expect(phoneButtons('between_runs', null)).toEqual({ chaos: false, toggle: null });
  });

  it('offers nothing during a replay', () => {
    expect(phoneButtons('running', 'admin', false, true)).toEqual({ chaos: false, toggle: null });
    expect(phoneButtons('setup', null, true, true)).toEqual({ chaos: false, toggle: null });
  });

  it('offers chaos and, to race control, a pause while the start lights count down', () => {
    expect(phoneButtons('setup', null, true)).toEqual({ chaos: true, toggle: null });
    expect(phoneButtons('paused', 'race_control', true)).toEqual({ chaos: true, toggle: 'pause' });
    expect(phoneButtons('between_runs', 'admin', true)).toEqual({ chaos: true, toggle: 'pause' });
  });
});

describe('toggleHeldBy', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);
  const paused = {
    state: 'paused',
    chaos_switches: [],
    track: { lanes: [{ name: 'Inside' }] },
  } as unknown as Snapshot;
  const box = (state: string) =>
    ({
      id: 'box',
      name: 'Box',
      main: true,
      on_failure: 'pause',
      state,
      clock: 'main',
      timing_inputs: true,
    }) as unknown as DeviceStatus;

  it('holds a resume back while a device is missing, as race control does', () => {
    expect(toggleHeldBy('resume', paused, [box('failed')], t)).toContain('Box');
    expect(toggleHeldBy('resume', paused, [box('connected')], t)).toBeNull();
  });

  it('never holds back a pause, nor a button not shown', () => {
    const running = { ...paused, state: 'running' } as Snapshot;
    expect(toggleHeldBy('pause', running, [box('failed')], t)).toBeNull();
    expect(toggleHeldBy(null, paused, [box('failed')], t)).toBeNull();
  });
});
