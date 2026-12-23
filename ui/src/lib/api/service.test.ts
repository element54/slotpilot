import { describe, expect, it } from 'vitest';
import { diagnosticsUrl } from './service';
import { fakeApi, json } from './testApi';

describe('Api', () => {
  it('uses the service endpoints, whose stop and restart answer without a body', async () => {
    const { api, calls } = fakeApi((url) =>
      url.endsWith('/log')
        ? json(200, { lines: [{ seq: 3, text: 'line' }] })
        : new Response(null, { status: 202 }),
    );
    expect(await api.serviceLog()).toEqual([{ seq: 3, text: 'line' }]);
    expect(await api.restartService()).toBeUndefined();
    expect(await api.stopService()).toBeUndefined();
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/service/log',
      'POST /api/service/restart',
      'POST /api/service/stop',
    ]);
  });

  it('says whether names are replaced in the diagnostics package', () => {
    expect(diagnosticsUrl(true)).toBe('/api/service/diagnostics?replace_names=true');
    expect(diagnosticsUrl(false)).toBe('/api/service/diagnostics?replace_names=false');
  });
});
