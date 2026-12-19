import { describe, expect, it } from 'vitest';
import { logosShown } from './logo';

const TRACK = '/api/track/logo';
const IMAGE = '/api/extensions/club/files/images/club.svg?v=1';

describe('the block logo', () => {
  it("shows the one logo by default: the track's, else the theme's", () => {
    expect(logosShown({}, TRACK, true)).toEqual({ image: null, track: TRACK, theme: true });
    expect(logosShown({}, null, true)).toEqual({ image: null, track: null, theme: true });
  });

  it("puts the layout's image first", () => {
    expect(logosShown({}, TRACK, true, IMAGE)).toEqual({ image: IMAGE, track: TRACK, theme: true });
  });

  it("leaves out the theme's logo and the layout's image with `display` off", () => {
    expect(logosShown({ display: false }, TRACK, true, IMAGE)).toEqual({
      image: null,
      track: TRACK,
      theme: false,
    });
  });

  it("leaves out the track's logo with `track` off", () => {
    expect(logosShown({ track: false }, TRACK, true, IMAGE)).toEqual({
      image: IMAGE,
      track: null,
      theme: true,
    });
    expect(logosShown({ track: false }, TRACK, true)).toEqual({
      image: null,
      track: null,
      theme: true,
    });
  });

  it("hides the display's logo when the display hides it, not the layout's image", () => {
    expect(logosShown({}, null, false, IMAGE)).toEqual({ image: IMAGE, track: null, theme: false });
    expect(logosShown({}, null, false)).toEqual({ image: null, track: null, theme: false });
  });
});
