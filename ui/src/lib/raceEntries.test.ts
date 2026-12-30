import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import type { Snapshot } from './protocol';
import { raceEntries } from './raceEntries';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);
const name = (row: number) => ['Anna', 'Bert'][row];
const both = { penalties: true, corrections: true };

const penalty = (id: number, more: object = {}) => ({
  id,
  lane: 0,
  heat: null,
  lap: 9,
  name: null,
  penalty: { kind: 'time', time_ms: 5000 },
  source: 'race_control',
  status: 'active',
  ...more,
});
const correction = (id: number, more: object = {}) => ({
  id,
  lane: 1,
  heat: null,
  correction: { kind: 'split_lap', lap: 6 },
  revoked: false,
  ...more,
});
const snapshot = (penalties: object[], corrections: object[], heat: number | null = null) =>
  ({
    penalties,
    corrections,
    meeting: heat === null ? null : { shown_heat: heat },
  }) as unknown as Snapshot;

describe('the list of penalties and corrections', () => {
  it('has both, each newest first, with source and status', () => {
    const list = raceEntries(
      snapshot(
        [penalty(1, { source: 'false_start' }), penalty(2, { name: 'Cut', status: 'pending' })],
        [correction(1)],
      ),
      both,
      name,
      t,
    );
    expect(list.map((entry) => [entry.kind, entry.id, entry.who])).toEqual([
      ['penalty', 2, 'Anna'],
      ['penalty', 1, 'Anna'],
      ['correction', 1, 'Bert'],
    ]);
    expect(list[0].what).toContain('Cut');
    expect(list[0].meta).toBe(
      `${t('penalties.lap', { lap: 9 })} · ${t('penalties.status.pending')}`,
    );
    expect(list[1].meta).toContain(t('penalties.source.false_start'));
  });

  it('has those of the run on show in a qualifying by turns', () => {
    const all = {
      ...snapshot([penalty(1, { heat: 0 }), penalty(2, { heat: 1 })], []),
      qualifying: { plan: { shown_run: 0 } },
    } as unknown as Snapshot;
    const list = raceEntries(all, both, name, t);
    expect(list.map((entry) => entry.revoke)).toEqual([{ type: 'revoke_penalty', id: 1, heat: 0 }]);
  });

  it('takes back what still counts, of corrections only the latest of a driver', () => {
    const list = raceEntries(
      snapshot([penalty(1, { status: 'revoked' }), penalty(2)], [correction(1), correction(2)]),
      both,
      name,
      t,
    );
    expect(list.map((entry) => [entry.struck, entry.revoke])).toEqual([
      [false, { type: 'revoke_penalty', id: 2 }],
      [true, null],
      [false, { type: 'revoke_correction', id: 2 }],
      [false, null],
    ]);
  });

  it('keeps to the heat on show and to what one may give', () => {
    const all = snapshot(
      [penalty(1, { heat: 0 }), penalty(2, { heat: 1 })],
      [correction(3, { heat: 1 })],
      1,
    );
    expect(raceEntries(all, both, name, t).map((entry) => entry.revoke)).toEqual([
      { type: 'revoke_penalty', id: 2, heat: 1 },
      { type: 'revoke_correction', id: 3, heat: 1 },
    ]);
    const only = raceEntries(all, { penalties: false, corrections: true }, name, t);
    expect(only.map((entry) => entry.kind)).toEqual(['correction']);
  });
});
