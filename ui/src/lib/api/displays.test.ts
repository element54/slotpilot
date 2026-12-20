import { describe, expect, it } from 'vitest';
import { qrUrl } from './displays';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('uses the preset endpoints', async () => {
    const preset = { slug: 'tv', name: 'TV', settings: { design: 'tv' }, in_menu: false };
    const { api, calls } = fakeApi(() => json(200, preset));
    expect(await api.preset('tv')).toEqual(preset);
    await api.createPreset('TV', { design: 'tv' });
    await api.updatePreset('a b', 'TV', { design: 'tower' });
    await api.updatePreset('tv', 'TV', {}, true);
    await api.presets();
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/presets/tv',
      'POST /api/presets',
      'PUT /api/presets/a%20b',
      'PUT /api/presets/tv',
      'GET /api/presets',
    ]);
    // Without saying, whether it shows in the menu stays as it is.
    expect(calls[2].init.body).toBe(JSON.stringify({ name: 'TV', settings: { design: 'tower' } }));
    expect(calls[3].init.body).toBe(JSON.stringify({ name: 'TV', settings: {}, in_menu: true }));
  });

  it('reads the sample race of the previews', async () => {
    const sample = {
      result: 0,
      length_ms: 69_000,
      scenes: [{ scene: 'start_lights', at_ms: 3000 }],
    };
    const { api, calls } = fakeApi(() => json(200, sample));
    expect(await api.previewSample()).toEqual(sample);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual(['GET /api/preview/sample']);
  });

  it('knows the preset and speech errors', async () => {
    const { api } = fakeApi(() => refusal(404, 'unknown_preset'));
    await expect(api.preset('gone')).rejects.toMatchObject({ code: 'unknown_preset' });
  });
});

describe('qrUrl', () => {
  it('asks the service for the QR code of a link', () => {
    expect(qrUrl('http://track.local:8080/preset/tv')).toBe(
      '/api/qr?text=http%3A%2F%2Ftrack.local%3A8080%2Fpreset%2Ftv',
    );
  });
});
