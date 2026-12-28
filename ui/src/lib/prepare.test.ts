import { describe, expect, it, vi } from 'vitest';
import type { Lane } from './protocol';
import { PrepareSender, prepareItems, saidOnce } from './prepare';
import { driverRef } from './testDrivers';

const lane = (index: number, driver: string | null): Lane =>
  ({
    index,
    name: null,
    driver: driver === null ? null : driverRef(index, driver),
  }) as unknown as Lane;

const speech = {
  speak: true,
  entries: [],
  fallback_after_s: 3,
  output: 'auto' as const,
  muted: [] as string[],
  short: [] as string[],
  prepare: true,
  voices: {},
};

describe('prepareItems', () => {
  const lanes = [lane(0, 'Anna Berg'), lane(1, 'Max'), lane(2, null)];

  it('lists the announcements without times for the drivers on the track', () => {
    const items = prepareItems(lanes, 'race', speech, [20, 5]);
    const de = items.filter((item) => item.language === 'de').map((item) => item.text);
    expect(de).toContain('Start!');
    expect(de).toContain('Max übernimmt die Führung');
    expect(de).toContain('Anna: letzte Runde');
    expect(de).toContain('Rennen beendet. Sieger: Max');
    expect(de).toContain('Max im Ziel, Platz 2');
    expect(de).toContain('Anna: Tankinhalt 20 %');
    expect(de).toContain('Anna: Tankinhalt 5 %');
    expect(de.some((text) => text.includes('Spur 3'))).toBe(false);
    expect(items.some((item) => item.text.includes('Berg'))).toBe(false);
    expect(de.some((text) => /\d,\d/.test(text))).toBe(false);
    expect(new Set(de).size).toBe(de.length);
    expect(items.map((item) => item.text)).toContain('Max takes the lead');
  });

  it('lists the chaos buttons that lanes share with all their drivers', () => {
    const items = prepareItems(lanes, 'race', speech, [], {
      tireReminders: null,
      rain: false,
      sharedChaos: [[0, 1]],
    });
    expect(items).toContainEqual({ language: 'de', text: 'Chaos: Anna und Max' });
    expect(items).toContainEqual({ language: 'en', text: 'Chaos: Anna and Max' });
  });

  it('lists tires and rain only when the race profile has them', () => {
    const texts = (simulation?: Parameters<typeof prepareItems>[4]) =>
      prepareItems(lanes, 'race', speech, [], simulation)
        .filter((item) => item.language === 'de')
        .map((item) => item.text);
    expect(texts().some((text) => text.includes('Reifen') || text.includes('Regen'))).toBe(false);
    const de = texts({ tireReminders: [30], rain: true });
    expect(de).toContain('Reifen Anna: 30 %');
    expect(de).toContain('Max: Reifen abgefahren');
    expect(de).toContain('Max: Reifen gewechselt, Regenreifen');
    expect(de).toContain('Regen: die Bahn ist nass');
    expect(de).toContain('Regen vorbei: die Bahn ist trocken');
    expect(de.some((text) => text.startsWith('Gefahr'))).toBe(false);
    const knockout = texts({ tireReminders: null, rain: false, knockout: true });
    expect(knockout).toContain('Gefahr: Max');
    expect(knockout).toContain('Ausgeschieden: Anna');
  });

  it('takes the short forms chosen and leaves out muted events', () => {
    const items = prepareItems(
      lanes,
      'race',
      {
        ...speech,
        short: ['fastest_lap', 'finished', 'fuel_low'],
        muted: ['lead_change'],
      },
      [20, 5],
    );
    const de = items.filter((item) => item.language === 'de').map((item) => item.text);
    expect(de).toContain('Max schnellste Runde');
    expect(de).toContain('Max im Ziel');
    expect(de.filter((text) => text.startsWith('Anna: Tank'))).toEqual([
      'Anna: Tankinhalt niedrig',
      'Anna: Tank leer',
    ]);
    expect(de).not.toContain('Max im Ziel, Platz 2');
    expect(de).not.toContain('Max übernimmt die Führung');
  });

  it('prepares nothing while speech or preparing is off', () => {
    expect(prepareItems(lanes, 'race', { ...speech, speak: false }, [])).toEqual([]);
    expect(prepareItems(lanes, 'race', { ...speech, prepare: false }, [])).toEqual([]);
  });
});

describe('saidOnce', () => {
  it('is any announcement with a lap time', () => {
    expect(saidOnce({ kind: 'lap_completed', lane: 0, lap: 2, time_ms: 4_000 }, false)).toBe(true);
    expect(saidOnce({ kind: 'fastest_lap', lane: 0, time_ms: 4_000 }, false)).toBe(true);
    expect(saidOnce({ kind: 'fastest_lap', lane: 0, time_ms: 4_000 }, true)).toBe(false);
    expect(saidOnce({ kind: 'personal_best', lane: 0, time_ms: 4_000 }, false)).toBe(true);
    expect(saidOnce({ kind: 'track_record', lane: 0, time_ms: 4_000 }, false)).toBe(true);
    expect(saidOnce({ kind: 'track_record', lane: 0, time_ms: 4_000 }, true)).toBe(false);
    expect(saidOnce({ kind: 'finished', lane: 0, position: 1 }, false)).toBe(false);
    expect(saidOnce({ kind: 'race_started' }, false)).toBe(false);
  });
});

describe('PrepareSender', () => {
  it('sends a changed list once it settles, and the same list only once', async () => {
    vi.useFakeTimers();
    const sent: string[][] = [];
    const sender = new PrepareSender(async (items) => {
      sent.push(items.map((item) => item.text));
    }, 1_000);
    const item = (text: string) => ({ language: 'de', text });
    sender.update([item('a')]);
    sender.update([item('a'), item('b')]);
    await vi.advanceTimersByTimeAsync(999);
    expect(sent).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(sent).toEqual([['a', 'b']]);
    sender.update([item('a'), item('b')]);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(sent).toHaveLength(1);
    sender.stop();
    vi.useRealTimers();
  });

  it('tries again with the next change after a failure', async () => {
    vi.useFakeTimers();
    let fail = true;
    const sent: number[] = [];
    const sender = new PrepareSender(async (items) => {
      if (fail) throw new Error('offline');
      sent.push(items.length);
    }, 10);
    const items = [{ language: 'de', text: 'a' }];
    sender.update(items);
    await vi.advanceTimersByTimeAsync(10);
    fail = false;
    sender.update(items);
    await vi.advanceTimersByTimeAsync(10);
    expect(sent).toEqual([1]);
    vi.useRealTimers();
  });
});
