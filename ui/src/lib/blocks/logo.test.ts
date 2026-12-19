import { describe, expect, it } from 'vitest';
import { logosShown } from './logo';

describe('the block logo', () => {
  it("shows the display's logo and the track's by default", () => {
    expect(logosShown({}, '/api/track/logo')).toEqual({
      display: true,
      image: null,
      track: '/api/track/logo',
    });
  });

  it('shows no logo of the track without one', () => {
    expect(logosShown({}, null)).toEqual({ display: true, image: null, track: null });
  });

  it('leaves out each logo switched off', () => {
    expect(logosShown({ display: false }, '/logo')).toEqual({
      display: false,
      image: null,
      track: '/logo',
    });
    expect(logosShown({ track: false }, '/logo')).toEqual({
      display: true,
      image: null,
      track: null,
    });
  });

  it("shows the layout's image in place of the display's logo, and only where that shows", () => {
    const image = '/api/extensions/club/files/images/club.svg?v=1';
    expect(logosShown({}, '/logo', image)).toEqual({ display: true, image, track: '/logo' });
    expect(logosShown({ display: false }, '/logo', image)).toEqual({
      display: false,
      image: null,
      track: '/logo',
    });
  });
});
