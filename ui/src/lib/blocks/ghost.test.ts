import { describe, expect, it } from 'vitest';
import { ghostNote } from './ghost';

describe('the block ghost', () => {
  const ghost = { source: 'track', laps: null } as const;

  it('shows the bars in practice and qualifying with the ghost on', () => {
    expect(ghostNote('practice', ghost)).toBeNull();
    expect(ghostNote('qualifying', ghost)).toBeNull();
  });

  it('says why there are none otherwise', () => {
    expect(ghostNote('practice', null)).toBe('blocks.ghost.off');
    expect(ghostNote('race', ghost)).toBe('blocks.ghost.not_now');
  });
});
