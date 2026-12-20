import { describe, expect, it } from 'vitest';
import { type BrowserSettings, printLogoUrl } from './settings';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads and changes the service settings', async () => {
    const settings = { session_lifetime_h: 8, open_race_control: true };
    const { api, calls } = fakeApi(() => json(200, settings));
    expect(await api.settings()).toEqual(settings);
    await api.setSettings(settings);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/settings',
      'PUT /api/settings',
    ]);
    expect(calls[1].init.body).toBe(JSON.stringify(settings));
  });

  it('reads and changes what opens after the start', async () => {
    const choice: BrowserSettings = {
      open: [{ kind: 'home' }, { kind: 'preset', slug: 'tv' }],
    };
    const { api, calls } = fakeApi(() => json(200, choice));
    expect(await api.browserSettings()).toEqual(choice);
    await api.setBrowserSettings(choice);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/settings/browser',
      'PUT /api/settings/browser',
    ]);
    expect(calls[1].init.body).toBe(JSON.stringify(choice));
  });

  it('reads the address for displays and changes its setting', async () => {
    const settings = { fixed: 'http://slotpilot.local:8080', automatic: { address: null } };
    const { api, calls } = fakeApi(() => json(200, settings));
    await api.displayAddress();
    expect(await api.displayAddressSettings()).toEqual(settings);
    await api.setDisplayAddressSettings({ fixed: 'http://slotpilot.local:8080' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/display-address',
      'GET /api/settings/display-address',
      'PUT /api/settings/display-address',
    ]);
    expect(calls[2].init.body).toBe(JSON.stringify({ fixed: 'http://slotpilot.local:8080' }));
  });

  it('knows a session lifetime out of range', async () => {
    const { api } = fakeApi(() => refusal(400, 'invalid_lifetime'));
    await expect(
      api.setSettings({ session_lifetime_h: 0, open_race_control: false }),
    ).rejects.toMatchObject({
      code: 'invalid_lifetime',
    });
  });

  it('reads, uploads and removes the logo for printouts', async () => {
    const settings = { logo: '/api/print-logo?v=12', track_logo: null };
    const { api, calls } = fakeApi(() => json(200, settings));
    expect(await api.printSettings()).toEqual(settings);
    const logo = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    expect(await api.putPrintLogo(logo)).toEqual(settings);
    expect(await api.deletePrintLogo()).toEqual(settings);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/settings/print',
      'PUT /api/print-logo',
      'DELETE /api/print-logo',
    ]);
    expect(calls[1].init.body).toBe(logo);
    expect(calls[1].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(printLogoUrl()).toBe('/api/print-logo');
    expect(printLogoUrl('12 3')).toBe('/api/print-logo?v=12%203');
  });
});
