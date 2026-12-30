import { describe, expect, it } from 'vitest';
import type { Api, EveningDetail, PrintSettings } from './api';
import {
  dayTrackLogo,
  SLOTPILOT_PRINT_LOGO,
  certificateLogos,
  firstThatLoads,
  loadPrintSettings,
  loadedLogo,
  printTrackLogo,
  printoutLogos,
} from './printLogo';

const PRINT = '/api/print-logo?v=7';
const TRACK = '/api/tracks/club/logo?v=3';
const DESIGN = '/api/extensions/gold/files/logo.svg';
const THEME = '/api/extensions/club/files/images/logo.svg';

const settings = (logo: string | null, track_logo: string | null): PrintSettings => ({
  logo,
  track_logo,
});

describe('printoutLogos', () => {
  it("are the logo for printouts, the track's, the display theme's, then SlotPilot's", () => {
    expect(printoutLogos(settings(PRINT, TRACK), TRACK, THEME)).toEqual([
      PRINT,
      TRACK,
      THEME,
      SLOTPILOT_PRINT_LOGO,
    ]);
  });

  it('leave out each one there is none of', () => {
    expect(printoutLogos(settings(null, TRACK), TRACK, null)).toEqual([
      TRACK,
      SLOTPILOT_PRINT_LOGO,
    ]);
    expect(printoutLogos(settings(PRINT, null), null, THEME)).toEqual([
      PRINT,
      THEME,
      SLOTPILOT_PRINT_LOGO,
    ]);
    expect(printoutLogos(settings(null, null), null, null)).toEqual([SLOTPILOT_PRINT_LOGO]);
  });

  it('count an empty address as none', () => {
    expect(printoutLogos(settings('', TRACK), '', '')).toEqual([SLOTPILOT_PRINT_LOGO]);
  });

  it("take the track's logo while the settings are not known", () => {
    expect(printoutLogos(null, TRACK, null)).toEqual([TRACK, SLOTPILOT_PRINT_LOGO]);
  });

  it("end with SlotPilot's logo for light pages, as paper is white", () => {
    expect(SLOTPILOT_PRINT_LOGO).toBe('/logo-light.svg');
  });
});

describe('certificateLogos', () => {
  it("put the design's logo first", () => {
    expect(certificateLogos(DESIGN, settings(PRINT, TRACK), TRACK, THEME)).toEqual([
      DESIGN,
      PRINT,
      TRACK,
      THEME,
      SLOTPILOT_PRINT_LOGO,
    ]);
  });

  it('are those of a printout without one', () => {
    expect(certificateLogos(null, settings(null, TRACK), TRACK, null)).toEqual([
      TRACK,
      SLOTPILOT_PRINT_LOGO,
    ]);
    expect(certificateLogos('', null, null, null)).toEqual([SLOTPILOT_PRINT_LOGO]);
  });
});

describe('the logo shown of a chain', () => {
  const chain = [PRINT, TRACK, SLOTPILOT_PRINT_LOGO];

  it('is the first that is not known to fail, once it has loaded', () => {
    const loaded = new Map([
      [PRINT, `${PRINT}&x`],
      [SLOTPILOT_PRINT_LOGO, '/logo-light.svg?v=1'],
    ]);
    expect(loadedLogo(chain, loaded, new Set())).toBe(`${PRINT}&x`);
    expect(loadedLogo(chain, loaded, new Set([PRINT, TRACK]))).toBe('/logo-light.svg?v=1');
  });

  it('is none while the first not known to fail still loads, not one after it', () => {
    const loaded = new Map([[SLOTPILOT_PRINT_LOGO, '/logo-light.svg?v=1']]);
    expect(loadedLogo(chain, loaded, new Set([PRINT]))).toBeNull();
  });

  it('is none when all fail', () => {
    expect(loadedLogo(chain, new Map(), new Set(chain))).toBeNull();
    expect(loadedLogo([], new Map(), new Set())).toBeNull();
  });
});

describe('firstThatLoads', () => {
  it('tries the logos in turn and gives the first that loads', async () => {
    const tried: string[] = [];
    const loads = async (address: string) => {
      tried.push(address);
      return address !== PRINT;
    };
    expect(await firstThatLoads([PRINT, TRACK, SLOTPILOT_PRINT_LOGO], loads)).toBe(TRACK);
    expect(tried).toEqual([PRINT, TRACK]);
  });

  it('gives none when none loads', async () => {
    expect(await firstThatLoads([PRINT, TRACK], async () => false)).toBeNull();
    expect(await firstThatLoads([], async () => true)).toBeNull();
  });
});

describe('printTrackLogo', () => {
  it('takes the track a saved result was driven on, not the chosen one', () => {
    const result = { track_logo: '/api/foreign-tracks/u/logo?v=1' };
    expect(printTrackLogo(settings(PRINT, TRACK), result)).toBe(result.track_logo);
    expect(printTrackLogo(null, result)).toBe(result.track_logo);
    expect(printTrackLogo(settings(PRINT, TRACK), { track_logo: null })).toBeNull();
  });

  it('takes the chosen track profile without a result', () => {
    expect(printTrackLogo(settings(PRINT, TRACK))).toBe(TRACK);
    expect(printTrackLogo(settings(PRINT, TRACK), null)).toBe(TRACK);
  });

  it('gives none when the chosen track profile has no logo or is not known', () => {
    expect(printTrackLogo(settings(PRINT, null))).toBeNull();
    expect(printTrackLogo(settings(PRINT, ''))).toBeNull();
    expect(printTrackLogo(null)).toBeNull();
  });

  it('puts the logo of a result in front of the chain', () => {
    const result = { track_logo: '/api/tracks/club/logo?v=3' };
    const none = settings(null, '/api/tracks/other/logo');
    expect(printoutLogos(none, printTrackLogo(none, result), null)[0]).toBe(result.track_logo);
  });
});

describe('dayTrackLogo', () => {
  const on = (track_logo: string | null, foreign_track?: { uuid: string; name: string }) =>
    ({ evening: { day: { track: null, foreign_track } }, track_logo }) as unknown as EveningDetail;

  it('never puts the track here above a day on another one', () => {
    const guests = { uuid: 'u', name: 'Guests' };
    const logo = '/api/foreign-tracks/u/logo?v=1';
    expect(dayTrackLogo(settings(null, TRACK), on(null))).toBe(TRACK);
    expect(dayTrackLogo(settings(null, TRACK), on(logo, guests))).toBe(logo);
    expect(dayTrackLogo(settings(null, TRACK), on(null, guests))).toBeNull();
  });
});

describe('loadPrintSettings', () => {
  it('gives what the service answers', async () => {
    const api = { printSettings: async () => settings(PRINT, TRACK) } as unknown as Api;
    expect(await loadPrintSettings(api)).toEqual(settings(PRINT, TRACK));
  });

  it('gives none when the service cannot answer', async () => {
    const api = {
      printSettings: async () => {
        throw new Error('offline');
      },
    } as unknown as Api;
    expect(await loadPrintSettings(api)).toBeNull();
  });
});
