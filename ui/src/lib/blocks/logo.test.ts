import { describe, expect, it } from 'vitest';
import { logosShown } from './logo';

describe('the block logo', () => {
  it("shows the display's logo and the track's by default", () => {
    expect(logosShown({}, '/api/track/logo')).toEqual({ display: true, track: '/api/track/logo' });
  });

  it('shows no logo of the track without one', () => {
    expect(logosShown({}, null)).toEqual({ display: true, track: null });
  });

  it('leaves out each logo switched off', () => {
    expect(logosShown({ display: false }, '/logo')).toEqual({ display: false, track: '/logo' });
    expect(logosShown({ track: false }, '/logo')).toEqual({ display: true, track: null });
  });
});
