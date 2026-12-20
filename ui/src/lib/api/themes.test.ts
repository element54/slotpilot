import { describe, expect, it } from 'vitest';
import { ApiError } from './errors';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads themes and chooses one per area', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    await api.appearance();
    await api.themes();
    await api.theme('club colours');
    await api.setAppearance({ display: 'slotpilot-neon', interface: null });
    await api.theme('club/night sky');
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'GET /api/appearance',
      'GET /api/themes',
      'GET /api/themes/club%20colours',
      'PUT /api/settings/appearance',
      'GET /api/themes/club/night%20sky',
    ]);
    expect(JSON.parse(String(calls[3].init.body))).toEqual({
      display: 'slotpilot-neon',
      interface: null,
    });
    for (const [status, code] of [
      [404, 'unknown_theme'],
      [409, 'theme_unusable'],
    ] as const) {
      const refused = fakeApi(() => refusal(status, code, { field: 'display' }));
      const error = (await refused.api
        .setAppearance({ display: 'x', interface: null })
        .catch((e: unknown) => e)) as ApiError;
      expect(error.code).toBe(code);
      expect(error.details).toEqual({ field: 'display' });
    }
  });

  it('makes and changes themes', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const logo = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const font = new Blob(['wOF2']);
    await api.createTheme('Club colours');
    await api.createTheme('My neon', 'slotpilot-neon');
    await api.updateTheme('club colours', { name: 'Club', dark: { accent: '#38bdf8' } });
    await api.putThemeFile('club', 'logo-light', logo);
    await api.putThemeFile('club', 'font-text-0', font, {
      family: 'Club Sans',
      weight: '100 900',
      style: 'italic',
    });
    await api.deleteThemeFile('club', 'background-dark');
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'POST /api/themes',
      'POST /api/themes',
      'PUT /api/themes/club%20colours',
      'PUT /api/themes/club/files/logo-light',
      'PUT /api/themes/club/files/font-text-0?family=Club+Sans&weight=100+900&style=italic',
      'DELETE /api/themes/club/files/background-dark',
    ]);
    expect(JSON.parse(String(calls[0].init.body))).toEqual({ name: 'Club colours' });
    expect(JSON.parse(String(calls[1].init.body))).toEqual({
      name: 'My neon',
      copy_of: 'slotpilot-neon',
    });
    expect(JSON.parse(String(calls[2].init.body))).toEqual({
      name: 'Club',
      dark: { accent: '#38bdf8' },
    });
    expect(calls[3].init.body).toBe(logo);
    expect(calls[3].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(calls[4].init.headers).toEqual({ 'Content-Type': 'application/octet-stream' });
    const refused = fakeApi(() =>
      refusal(400, 'theme_invalid', { reason: 'bad_color', field: 'dark.accent' }),
    );
    const error = (await refused.api
      .updateTheme('club', { name: 'Club', dark: { accent: 'red' } })
      .catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('theme_invalid');
    expect(error.details).toEqual({ reason: 'bad_color', field: 'dark.accent' });
  });
});
