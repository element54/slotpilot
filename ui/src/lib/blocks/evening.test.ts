import { describe, expect, it } from 'vitest';
import type { SnapshotEvening } from '../evening';
import { translate, type MessageKey, type Params } from '../i18n';
import { eveningSteps } from './evening';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const evening = {
  id: 1,
  name: 'Club night',
  current: 1,
  running: null,
  sections: [
    { kind: 'practice', profile_name: 'Free', race_profile: 'free', status: 'done' },
    { kind: 'race', profile_name: 'Sprint', race_profile: 'sprint', status: 'pending' },
  ],
} as unknown as SnapshotEvening;

describe('the block evening', () => {
  it('has every section of the evening, the next one marked', () => {
    const steps = eveningSteps(evening, {}, t);
    expect(steps.map((step) => [step.index, step.status, step.next])).toEqual([
      [0, 'done', false],
      [1, 'pending', true],
    ]);
    expect(steps[1].title).toContain('Sprint');
  });

  it('leaves out the sections driven when wished', () => {
    expect(eveningSteps(evening, { done: false }, t).map((step) => step.index)).toEqual([1]);
  });

  it('has none without an evening', () => {
    expect(eveningSteps(undefined, {}, t)).toEqual([]);
  });
});
