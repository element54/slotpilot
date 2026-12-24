import { describe, expect, it } from 'vitest';
import type { LapLogSettings, PrintSettings, ResultSettings } from './api';
import { EditorForm } from './editorForm.svelte';
import { keepImage, type ImageChange } from './imageChange';
import {
  outlierPercentValid,
  printedLogo,
  resultSettingsForm,
  saveResultSettings,
  slowestCounted,
} from './resultSettings';

describe('the threshold for outliers', () => {
  it('is a whole number from 1 to 1000', () => {
    for (const percent of [1, 50, 1000]) expect(outlierPercentValid(percent)).toBe(true);
    for (const percent of [0, 1001, 2.5, -5, null, Number.NaN]) {
      expect(outlierPercentValid(percent)).toBe(false);
    }
  });

  it('gives the slowest lap still counted', () => {
    expect(slowestCounted(8_000, 50)).toBe(12_000);
    expect(slowestCounted(8_000, 25)).toBe(10_000);
  });
});

const savedLogo = '/api/print-logo?v=1';
const chosen = (url: string): ImageChange => ({ kind: 'new', image: new Blob(['x']), url });

describe('the form of the result settings', () => {
  /** Whether the form counts as changed after `change`, with `saved` as
   * the logo it was filled with. */
  function changed(saved: string | null, change: ImageChange): boolean {
    let logo: ImageChange = keepImage;
    const form = new EditorForm(() => resultSettingsForm(50, true, saved, logo));
    logo = change;
    return form.dirty;
  }

  it('counts a logo chosen, replaced or removed as a change', () => {
    expect(changed(null, chosen('blob:new'))).toBe(true);
    expect(changed(savedLogo, chosen('blob:other'))).toBe(true);
    expect(changed(savedLogo, { kind: 'remove' })).toBe(true);
  });

  it('counts a logo kept, or none removed, as no change', () => {
    expect(changed(savedLogo, keepImage)).toBe(false);
    expect(changed(null, keepImage)).toBe(false);
    expect(changed(null, { kind: 'remove' })).toBe(false);
  });

  it('counts the threshold changed', () => {
    let percent = 50;
    const form = new EditorForm(() => resultSettingsForm(percent, true, savedLogo, keepImage));
    percent = 60;
    expect(form.dirty).toBe(true);
  });
});

describe('saving the result settings', () => {
  const print = (logo: string | null): PrintSettings => ({ logo, track_logo: null });

  function fakeApi() {
    const calls: string[] = [];
    return {
      calls,
      api: {
        setResultSettings: async (settings: ResultSettings) => {
          calls.push(`settings ${settings.outlier_percent}`);
          return settings;
        },
        setLapLogSettings: async (settings: LapLogSettings) => {
          calls.push(`free ${settings.count_free_driving}`);
          return settings;
        },
        putPrintLogo: async (image: Blob) => {
          calls.push(`put ${image.size}`);
          return print('/api/print-logo?v=2');
        },
        deletePrintLogo: async () => {
          calls.push('delete');
          return print(null);
        },
      },
    };
  }

  it('saves the threshold first, then the new logo', async () => {
    const { api, calls } = fakeApi();
    const saved = await saveResultSettings(api, 60, false, null, chosen('blob:new'));
    expect(calls).toEqual(['settings 60', 'free false', 'put 1']);
    expect(saved).toEqual({
      outlierPercent: 60,
      freeDriving: false,
      print: print('/api/print-logo?v=2'),
    });
  });

  it('saves the threshold first, then deletes the logo removed', async () => {
    const { api, calls } = fakeApi();
    const saved = await saveResultSettings(api, 50, false, savedLogo, { kind: 'remove' });
    expect(calls).toEqual(['settings 50', 'free false', 'delete']);
    expect(saved.print).toEqual(print(null));
  });

  it('leaves a logo kept, and deletes none that was not there', async () => {
    const { api, calls } = fakeApi();
    expect((await saveResultSettings(api, 50, false, savedLogo, keepImage)).print).toBeNull();
    expect((await saveResultSettings(api, 50, false, null, { kind: 'remove' })).print).toBeNull();
    expect(calls).toEqual(['settings 50', 'free false', 'settings 50', 'free false']);
  });

  it('sends no logo when the threshold is refused', async () => {
    const { api, calls } = fakeApi();
    api.setResultSettings = async () => {
      throw new Error('refused');
    };
    await expect(saveResultSettings(api, 50, false, null, chosen('blob:new'))).rejects.toThrow(
      'refused',
    );
    expect(calls).toEqual([]);
  });
});

describe('the logo printed', () => {
  const theme = '/api/extensions/club/files/logo.svg';

  it('is the logo for printouts when the form shows one', () => {
    expect(printedLogo('blob:new', '/api/tracks/club/logo?v=1', theme)).toEqual({ kind: 'own' });
    expect(printedLogo(savedLogo, null, null)).toEqual({ kind: 'own' });
  });

  it("is the track profile's logo without one", () => {
    expect(printedLogo(null, '/api/tracks/club/logo?v=1', theme)).toEqual({
      kind: 'track',
      url: '/api/tracks/club/logo?v=1',
    });
  });

  it("is the display theme's logo without that, else SlotPilot's", () => {
    expect(printedLogo(null, null, theme)).toEqual({ kind: 'theme', url: theme });
    expect(printedLogo(null, null, null)).toEqual({ kind: 'slotpilot', url: '/logo-light.svg' });
  });
});
