import { describe, expect, it } from 'vitest';
import type { Api, PrintSettings } from './api';
import { certificateLogo, loadPrintSettings, printTrackLogo, printoutLogo } from './printLogo';

const PRINT = '/api/print-logo?v=7';
const TRACK = '/api/tracks/club/logo?v=3';
const DESIGN = '/api/extensions/gold/files/logo.svg';

const settings = (logo: string | null, track_logo: string | null): PrintSettings => ({
  logo,
  track_logo,
});

describe('printoutLogo', () => {
  it('takes the logo for printouts first', () => {
    expect(printoutLogo(settings(PRINT, TRACK), TRACK)).toBe(PRINT);
    expect(printoutLogo(settings(PRINT, null), null)).toBe(PRINT);
  });

  it("takes the track's logo without a logo for printouts", () => {
    expect(printoutLogo(settings(null, TRACK), TRACK)).toBe(TRACK);
    expect(printoutLogo(settings(null, null), TRACK)).toBe(TRACK);
  });

  it('takes none without either', () => {
    expect(printoutLogo(settings(null, null), null)).toBeNull();
    expect(printoutLogo(settings(null, TRACK), null)).toBeNull();
  });

  it('counts an empty address as none', () => {
    expect(printoutLogo(settings('', TRACK), TRACK)).toBe(TRACK);
    expect(printoutLogo(settings('', null), '')).toBeNull();
  });

  it("takes the track's logo while the settings are not known", () => {
    expect(printoutLogo(null, TRACK)).toBe(TRACK);
    expect(printoutLogo(null, null)).toBeNull();
  });
});

describe('certificateLogo', () => {
  it("takes the design's logo first", () => {
    expect(certificateLogo(DESIGN, settings(PRINT, TRACK), TRACK)).toBe(DESIGN);
    expect(certificateLogo(DESIGN, null, null)).toBe(DESIGN);
  });

  it("takes the logo for printouts, then the track's, then none", () => {
    expect(certificateLogo(null, settings(PRINT, TRACK), TRACK)).toBe(PRINT);
    expect(certificateLogo(null, settings(null, TRACK), TRACK)).toBe(TRACK);
    expect(certificateLogo(null, settings(null, null), null)).toBeNull();
    expect(certificateLogo('', settings(null, null), null)).toBeNull();
  });
});

describe('printTrackLogo', () => {
  it("takes a saved result's own track profile, not the chosen one", () => {
    const result = { track: { id: 'old track', name: 'Old track' } };
    expect(printTrackLogo(settings(PRINT, TRACK), result)).toBe('/api/tracks/old%20track/logo');
    expect(printTrackLogo(null, result)).toBe('/api/tracks/old%20track/logo');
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
    const result = { track: { id: 'club', name: 'Club' } };
    const none = settings(null, '/api/tracks/other/logo');
    expect(printoutLogo(none, printTrackLogo(none, result))).toBe('/api/tracks/club/logo');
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
