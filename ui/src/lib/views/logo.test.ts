import { describe, expect, it } from 'vitest';
import { shownLogo, slotpilotLogo, viewLogos } from './logo';

const TRACK = '/api/tracks/club/logo?v=3';
const THEME = '/api/extensions/club/files/logo.svg';

describe("SlotPilot's logo", () => {
  it('has light lettering on dark pages and dark lettering on light ones', () => {
    expect(slotpilotLogo('dark')).toBe('/logo-dark.svg');
    expect(slotpilotLogo('light')).toBe('/logo-light.svg');
  });
});

describe('the logos of a race view', () => {
  it("are the track's, then the theme's, then SlotPilot's", () => {
    expect(viewLogos(TRACK, THEME, 'dark')).toEqual([TRACK, THEME, '/logo-dark.svg']);
  });

  it('leave out the track and the theme without a logo', () => {
    expect(viewLogos(null, THEME, 'light')).toEqual([THEME, '/logo-light.svg']);
    expect(viewLogos(TRACK, null, 'light')).toEqual([TRACK, '/logo-light.svg']);
    expect(viewLogos(null, null, 'dark')).toEqual(['/logo-dark.svg']);
    expect(viewLogos('', '', 'dark')).toEqual(['/logo-dark.svg']);
  });
});

describe('the logo a race view shows', () => {
  it('is the first of its logos', () => {
    expect(shownLogo(true, TRACK, THEME, 'dark')).toBe(TRACK);
    expect(shownLogo(true, null, THEME, 'dark')).toBe(THEME);
    expect(shownLogo(true, null, null, 'light')).toBe('/logo-light.svg');
  });

  it('is none when the display hides it', () => {
    expect(shownLogo(false, TRACK, THEME, 'dark')).toBeNull();
    expect(shownLogo(false, null, null, 'dark')).toBeNull();
  });
});
