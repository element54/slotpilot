import { describe, expect, it } from 'vitest';
import { chaosButton } from './chaos';

describe('chaosButton', () => {
  it('calls chaos while something runs or the start lights count down', () => {
    expect(chaosButton('running', false, [])).toEqual({ status: 'status.running', active: true });
    expect(chaosButton('setup', true, [])).toEqual({ status: 'lights.label', active: true });
  });

  it('says why nothing can be called otherwise', () => {
    expect(chaosButton('setup', false, [])).toEqual({ status: 'status.setup', active: false });
    expect(chaosButton('paused', false, [])).toEqual({ status: 'status.paused', active: false });
    expect(chaosButton('over', false, [])).toEqual({ status: 'status.over', active: false });
    expect(chaosButton('between_runs', false, [])).toEqual({
      status: 'status.between_runs',
      active: false,
    });
  });

  it('says when a chaos switch holds the race', () => {
    expect(chaosButton('paused', false, [null])).toEqual({
      status: 'chaos_view.switch_on',
      active: false,
    });
  });
});
