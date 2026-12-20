import { describe, expect, it } from 'vitest';
import type { Announcement } from '../protocol';
import { supersedes } from './supersede';

const fastest = (lane: number): Announcement => ({
  kind: 'fastest_lap',
  lane,
  time_ms: 4_000,
});
const personal = (lane: number): Announcement => ({
  kind: 'personal_best',
  lane,
  time_ms: 4_000,
});
const lap = (lane: number): Announcement => ({
  kind: 'lap_completed',
  lane,
  lap: 3,
  time_ms: 4_000,
});
const lead = (lane: number): Announcement => ({ kind: 'lead_change', lane });
const paused: Announcement = { kind: 'race_paused' };
const resumed: Announcement = { kind: 'race_resumed' };

describe('supersedes', () => {
  it('keeps only the newest refused start', () => {
    const run = { kind: 'start_refused', reason: 'run_over' } as const;
    const devices = { kind: 'start_refused', reason: 'not_connected' } as const;
    expect(supersedes(devices, run)).toBe(true);
    expect(supersedes(devices, { kind: 'race_paused' })).toBe(false);
    expect(supersedes({ kind: 'race_started' }, devices)).toBe(false);
  });

  it('drops a knock-out warning once the next one or the knock-out comes', () => {
    const danger = (lane: number): Announcement => ({ kind: 'knockout_warning', lane });
    const out: Announcement = { kind: 'knocked_out', lane: 2 };
    expect(supersedes(danger(1), danger(2))).toBe(true);
    expect(supersedes(out, danger(2))).toBe(true);
    expect(supersedes(out, lead(2))).toBe(false);
    expect(supersedes({ kind: 'race_over', winner: 1 }, out)).toBe(false);
  });

  it("keeps only the newest news of the weather and of a lane's tires", () => {
    const coming: Announcement = { kind: 'rain_coming', in_ms: 30_000 };
    const started: Announcement = { kind: 'rain_started' };
    expect(supersedes(started, coming)).toBe(true);
    expect(supersedes(coming, started)).toBe(true);
    expect(supersedes(started, paused)).toBe(false);
    const low = (lane: number): Announcement => ({ kind: 'tires_low', lane, percent: 20 });
    const changed: Announcement = { kind: 'tires_changed', lane: 0, rain: true };
    expect(supersedes(changed, low(0))).toBe(true);
    expect(supersedes(changed, low(1))).toBe(false);
    expect(supersedes({ kind: 'tires_worn', lane: 0 }, low(0))).toBe(true);
    expect(supersedes({ kind: 'race_over', winner: null }, changed)).toBe(true);
  });

  it('keeps only the newest fastest lap, of any lane', () => {
    expect(supersedes(fastest(1), fastest(0))).toBe(true);
    expect(supersedes(fastest(0), fastest(0))).toBe(true);
  });

  it('lets a fastest lap replace a personal best of the same lane only', () => {
    expect(supersedes(fastest(0), personal(0))).toBe(true);
    expect(supersedes(fastest(1), personal(0))).toBe(false);
    expect(supersedes(personal(0), fastest(0))).toBe(false);
  });

  it('lets a track record replace any fastest lap and a personal best of its lane', () => {
    const record = (lane: number): Announcement => ({ kind: 'track_record', lane, time_ms: 3_800 });
    expect(supersedes(record(0), fastest(1))).toBe(true);
    expect(supersedes(record(0), personal(0))).toBe(true);
    expect(supersedes(record(0), personal(1))).toBe(false);
    expect(supersedes(record(1), record(0))).toBe(true);
    expect(supersedes(fastest(0), record(0))).toBe(false);
  });

  it('keeps the newest personal best and lap time per lane', () => {
    expect(supersedes(personal(0), personal(0))).toBe(true);
    expect(supersedes(personal(1), personal(0))).toBe(false);
    expect(supersedes(lap(0), lap(0))).toBe(true);
    expect(supersedes(lap(1), lap(0))).toBe(false);
    expect(supersedes(fastest(0), lap(0))).toBe(false);
  });

  it('keeps only the newest lead change', () => {
    expect(supersedes(lead(1), lead(0))).toBe(true);
  });

  it('keeps only the newest fuel reminder of a lane', () => {
    const low = (lane: number, percent: number) => ({ kind: 'fuel_low', lane, percent }) as const;
    expect(supersedes(low(0, 5), low(0, 10))).toBe(true);
    expect(supersedes(low(1, 5), low(0, 10))).toBe(false);
  });

  it('keeps only the newest warning of an empty tank of a lane', () => {
    const empty = (lane: number) => ({ kind: 'fuel_empty', lane }) as const;
    expect(supersedes(empty(0), empty(0))).toBe(true);
    expect(supersedes(empty(1), empty(0))).toBe(false);
    for (const older of [paused, lead(0), { kind: 'final_lap', lane: 0 } as const, lap(0)]) {
      expect(supersedes(empty(0), older)).toBe(false);
    }
  });

  it('drops a low tank once it is empty and the final lap once finished', () => {
    expect(
      supersedes({ kind: 'fuel_empty', lane: 0 }, { kind: 'fuel_low', lane: 0, percent: 10 }),
    ).toBe(true);
    expect(
      supersedes({ kind: 'fuel_empty', lane: 1 }, { kind: 'fuel_low', lane: 0, percent: 10 }),
    ).toBe(false);
    expect(
      supersedes({ kind: 'finished', lane: 0, position: 1 }, { kind: 'final_lap', lane: 0 }),
    ).toBe(true);
    expect(
      supersedes({ kind: 'finished', lane: 1, position: 1 }, { kind: 'final_lap', lane: 0 }),
    ).toBe(false);
  });

  it('lets a pause and a resume cancel what came before', () => {
    expect(supersedes(resumed, paused)).toBe(true);
    expect(supersedes(resumed, { kind: 'chaos_called', lane: 0 })).toBe(true);
    expect(supersedes(resumed, { kind: 'connection_lost' })).toBe(true);
    expect(supersedes(paused, resumed)).toBe(true);
    expect(supersedes({ kind: 'chaos_called', lane: null }, resumed)).toBe(true);
    expect(supersedes(paused, paused)).toBe(false);
  });

  it('drops everything waiting when a run is discarded', () => {
    expect(supersedes({ kind: 'race_discarded' }, fastest(0))).toBe(true);
    expect(supersedes({ kind: 'heat_discarded', heat: 2 }, paused)).toBe(true);
  });

  it('drops the lap news when a run is over, but not who finished', () => {
    const over: Announcement = { kind: 'race_over', winner: 0 };
    for (const older of [lap(0), personal(0), fastest(1), lead(1)]) {
      expect(supersedes(over, older)).toBe(true);
    }
    expect(supersedes(over, { kind: 'final_lap', lane: 0 })).toBe(true);
    expect(supersedes(over, { kind: 'fuel_low', lane: 0, percent: 10 })).toBe(true);
    expect(supersedes({ kind: 'heat_over', heat: 1 }, fastest(0))).toBe(true);
    expect(supersedes({ kind: 'meeting_over', winner: null }, lead(0))).toBe(true);
    expect(supersedes(over, { kind: 'finished', lane: 0, position: 1 })).toBe(false);
    expect(supersedes(over, { kind: 'time_up' })).toBe(false);
  });

  it('never drops events that stand on their own', () => {
    const penalty: Announcement = {
      kind: 'penalty',
      lane: 0,
      penalty: { kind: 'disqualified' },
    };
    expect(supersedes(penalty, penalty)).toBe(false);
    expect(supersedes(fastest(0), penalty)).toBe(false);
    expect(supersedes({ kind: 'false_start', lane: 0, aborted: true }, paused)).toBe(false);
    expect(supersedes({ kind: 'time_up' }, lap(0))).toBe(false);
  });
});
