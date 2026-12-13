import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import {
  penaltiesOfHeat,
  penaltyBadges,
  penaltyFromInput,
  penaltyKindsFor,
  penaltyText,
  catalogOf,
  replacementMs,
  replacementOf,
  resultPenaltyFromInput,
  resultPenaltyKinds,
  resultPenaltyOf,
} from './penalties';
import type { RaceFile } from './profiles';
import type { PenaltyEntry } from './protocol';

const de = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('de', key, params);
const en = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

describe('penaltyText', () => {
  it('says what a penalty takes', () => {
    expect(penaltyText({ kind: 'time', time_ms: 5_000 }, de)).toBe('5 Sekunden Zeitstrafe');
    expect(penaltyText({ kind: 'time', time_ms: 1_000 }, en)).toBe('1 second time penalty');
    expect(penaltyText({ kind: 'time', time_ms: 2_500 }, en)).toBe('2.5 seconds time penalty');
    expect(penaltyText({ kind: 'laps', laps: 1 }, de)).toBe('1 Runde Abzug');
    expect(penaltyText({ kind: 'laps', laps: 2 }, en)).toBe('2 laps deducted');
    expect(penaltyText({ kind: 'stop_and_go' }, de)).toBe('Stop and Go');
    expect(penaltyText({ kind: 'disqualified' }, de)).toBe('Disqualifikation');
  });
});

describe('penaltyKindsFor', () => {
  it('offers no penalties in practice and no time in qualifying', () => {
    expect(penaltyKindsFor('practice')).toEqual([]);
    expect(penaltyKindsFor('qualifying')).toEqual(['laps', 'disqualified']);
    expect(penaltyKindsFor('race')).toEqual(['time', 'laps', 'stop_and_go', 'disqualified']);
    expect(penaltyKindsFor('mini')).toEqual(penaltyKindsFor('race'));
  });
});

describe('penaltyFromInput', () => {
  it('makes a penalty of a kind and a number', () => {
    expect(penaltyFromInput('time', 5)).toEqual({
      kind: 'time',
      time_ms: 5_000,
    });
    expect(penaltyFromInput('time', 2.5)).toEqual({
      kind: 'time',
      time_ms: 2_500,
    });
    expect(penaltyFromInput('laps', 2)).toEqual({ kind: 'laps', laps: 2 });
    expect(penaltyFromInput('stop_and_go', Number.NaN)).toEqual({
      kind: 'stop_and_go',
    });
    expect(penaltyFromInput('disqualified', 0)).toEqual({
      kind: 'disqualified',
    });
  });

  it('refuses nothing to take', () => {
    expect(penaltyFromInput('time', 0)).toBeNull();
    expect(penaltyFromInput('time', -1)).toBeNull();
    expect(penaltyFromInput('time', Number.NaN)).toBeNull();
    expect(penaltyFromInput('laps', 0)).toBeNull();
    expect(penaltyFromInput('laps', 1.5)).toBeNull();
  });
});

describe('penaltyBadges', () => {
  const none = { laps_deducted: 0, disqualified: false, stop_and_go: null };

  it('is empty without penalties', () => {
    expect(penaltyBadges(none, de)).toEqual([]);
  });

  it('shows laps taken off, an open stop-and-go and disqualification', () => {
    expect(penaltyBadges({ ...none, laps_deducted: 2 }, de)).toEqual(['−2 Runden']);
    expect(penaltyBadges({ ...none, stop_and_go: { laps_left: 2, stand_ms: null } }, de)).toEqual([
      'Stop & Go · noch 2 Runden',
    ]);
    expect(penaltyBadges({ ...none, stop_and_go: { laps_left: 0, stand_ms: null } }, en)).toEqual([
      'Stop & Go · this lap',
    ]);
    expect(penaltyBadges({ ...none, stop_and_go: { laps_left: 1, stand_ms: 2_300 } }, en)).toEqual([
      'Stop & Go · standing 2 s',
    ]);
    expect(penaltyBadges({ ...none, disqualified: true, laps_deducted: 1 }, en)).toEqual(['DSQ']);
  });
});

describe('penaltiesOfHeat', () => {
  const entry = (id: number, lane: number, heat: number | null): PenaltyEntry => ({
    id,
    heat,
    lane,
    penalty: { kind: 'disqualified' },
    status: 'active',
    lap: 0,
    name: null,
    source: 'race_control',
  });

  it('finds the penalties of a heat, newest first', () => {
    const all = [entry(0, 0, null), entry(1, 1, null), entry(2, 0, null)];
    expect(penaltiesOfHeat(all, null).map((p) => p.id)).toEqual([2, 1, 0]);
    const heats = [entry(0, 0, 0), entry(0, 0, 1), entry(1, 1, 1)];
    expect(penaltiesOfHeat(heats, 1).map((p) => [p.id, p.lane])).toEqual([
      [1, 1],
      [0, 0],
    ]);
  });
});

describe('resultPenaltyKinds', () => {
  it('offers in a saved result what the run allows', () => {
    expect(resultPenaltyKinds('practice')).toEqual([]);
    expect(resultPenaltyKinds('qualifying')).toEqual(['laps', 'disqualified']);
    expect(resultPenaltyKinds('meeting')).toEqual(['disqualified']);
    expect(resultPenaltyKinds('heat')).toEqual(['time', 'laps', 'stop_and_go', 'disqualified']);
  });
});

describe('resultPenaltyFromInput', () => {
  it('writes times in whole milliseconds and gives a stop-and-go its replacement', () => {
    expect(resultPenaltyFromInput('time', 2.5, 20)).toEqual({
      kind: 'time',
      time_ms: 2_500,
    });
    // Typed seconds become whole milliseconds once, without float drift.
    expect(resultPenaltyFromInput('time', 0.1 + 0.2, 20)).toEqual({
      kind: 'time',
      time_ms: 300,
    });
    expect(resultPenaltyFromInput('laps', 1, 20)).toEqual({
      kind: 'laps',
      laps: 1,
    });
    expect(resultPenaltyFromInput('stop_and_go', 0, 15)).toEqual({
      kind: 'stop_and_go',
      replacement_ms: 15_000,
    });
    expect(resultPenaltyFromInput('stop_and_go', 0, Number.NaN)).toBeNull();
    expect(resultPenaltyFromInput('disqualified', 0, 0)).toEqual({
      kind: 'disqualified',
    });
    expect(resultPenaltyFromInput('time', 0, 20)).toBeNull();
  });
});

describe('resultPenaltyOf', () => {
  it('turns a penalty of the run into one of a saved result', () => {
    expect(resultPenaltyOf({ kind: 'time', time_ms: 5500 }, 20)).toEqual({
      kind: 'time',
      time_ms: 5500,
    });
    expect(resultPenaltyOf({ kind: 'laps', laps: 2 }, 20)).toEqual({ kind: 'laps', laps: 2 });
    expect(resultPenaltyOf({ kind: 'disqualified' }, 20)).toEqual({ kind: 'disqualified' });
  });

  it('replaces a stop-and-go at once, as it can no longer be served', () => {
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, 15)).toEqual({
      kind: 'stop_and_go',
      replacement_ms: 15_000,
    });
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, 2.345)).toEqual({
      kind: 'stop_and_go',
      replacement_ms: 2_345,
    });
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, -1)).toBeNull();
  });

  it('refuses a stop-and-go whose replacement is not above 0, as the result schema does', () => {
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, 0)).toBeNull();
    // Rounds to 0 ms.
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, 0.0004)).toBeNull();
    expect(resultPenaltyOf({ kind: 'stop_and_go' }, 0.001)).toEqual({
      kind: 'stop_and_go',
      replacement_ms: 1,
    });
  });
});

describe('replacementMs', () => {
  it('takes seconds above 0 in whole milliseconds, as the race profile does', () => {
    expect(replacementMs(20)).toBe(20_000);
    expect(replacementMs(0.1 + 0.2)).toBe(300);
    expect(replacementMs(0)).toBeNull();
    expect(replacementMs(-5)).toBeNull();
    expect(replacementMs(Number.NaN)).toBeNull();
    expect(replacementMs(Number.POSITIVE_INFINITY)).toBeNull();
  });
});

describe('catalogOf', () => {
  const file = (penalties?: RaceFile['penalties']) => ({ penalties }) as RaceFile;

  it('reads the catalog of a race profile file in the units of the run', () => {
    expect(
      catalogOf(
        file({
          catalog: [
            { name: 'Cut', penalty: { kind: 'time', time_s: 5 } },
            { name: 'Off', penalty: { kind: 'stop_and_go' } },
          ],
        }),
      ),
    ).toEqual([
      { name: 'Cut', penalty: { kind: 'time', time_ms: 5000 } },
      { name: 'Off', penalty: { kind: 'stop_and_go' } },
    ]);
    expect(catalogOf(file())).toEqual([]);
  });

  it('reads the replacement of a stop-and-go, 20 s by default', () => {
    expect(replacementOf(file({ stop_and_go: { replacement_s: 30 } }))).toBe(30);
    expect(replacementOf(file())).toBe(20);
  });
});
