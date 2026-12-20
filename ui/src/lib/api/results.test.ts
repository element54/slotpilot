import { describe, expect, it } from 'vitest';
import { resultExportUrl } from './results';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('uses the result endpoints', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    await api.results();
    await api.result(4);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/results',
      'GET /api/results/4',
    ]);
    const { api: deleting, calls: deletes } = fakeApi(() => new Response(null, { status: 204 }));
    await deleting.deleteResult(4);
    expect(`${deletes[0].init.method} ${deletes[0].url}`).toBe('DELETE /api/results/4');
    expect(resultExportUrl(4, 'csv')).toBe('/api/results/4/export.csv');
  });

  it('names a run', async () => {
    const { api, calls } = fakeApi(() => json(200, { run: 'a1/b', name: 'Club race' }));
    expect(await api.setRunName('a1/b', 'Club race')).toEqual({ run: 'a1/b', name: 'Club race' });
    await api.setRunName('a1/b', null);
    expect(calls.map((c) => `${c.init.method} ${c.url} ${String(c.init.body)}`)).toEqual([
      'PUT /api/runs/a1%2Fb/name {"name":"Club race"}',
      'PUT /api/runs/a1%2Fb/name {"name":null}',
    ]);
  });

  it('gives and takes back penalties in saved results', async () => {
    const { api, calls } = fakeApi(() => json(200, { id: 4, run: 'r', result: {} }));
    await api.givePenalty(4, {
      lane: 1,
      driver: 7,
      penalty: { kind: 'time', time_ms: 5_000 },
      name: 'Pushing',
    });
    expect(`${calls[0].init.method} ${calls[0].url}`).toBe('POST /api/results/4/penalties');
    expect(JSON.parse(String(calls[0].init.body))).toEqual({
      lane: 1,
      driver: 7,
      penalty: { kind: 'time', time_ms: 5_000 },
      name: 'Pushing',
    });
    await api.revokePenalty(4, 2);
    expect(`${calls[1].init.method} ${calls[1].url}`).toBe('DELETE /api/results/4/penalties/2');
    const { api: refusing } = fakeApi(() => refusal(409, 'run_under_way'));
    await expect(refusing.revokePenalty(4, 0)).rejects.toMatchObject({ code: 'run_under_way' });
  });

  it('keeps certificate texts with a result and remembers the design', async () => {
    const { api, calls } = fakeApi(() => json(200, { design: 'retro' }));
    const texts = {
      event: 'Club race',
      location: 'Home',
      date: 'today',
      signature: 'Race control',
    };
    await api.setCertificate(4, texts);
    await api.forgetCertificate(4);
    expect(await api.certificateSettings()).toEqual({ design: 'retro' });
    await api.setCertificateSettings({ design: 'kids' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'PUT /api/results/4/certificate',
      'DELETE /api/results/4/certificate',
      'GET /api/settings/certificates',
      'PUT /api/settings/certificates',
    ]);
    expect(JSON.parse(String(calls[0].init.body))).toEqual(texts);
    expect(JSON.parse(String(calls[3].init.body))).toEqual({ design: 'kids' });
  });

  it('reads the run under way', async () => {
    const { api, calls } = fakeApi(() => refusal(404, 'no_run'));
    await expect(api.run()).rejects.toMatchObject({ code: 'no_run' });
    expect(calls[0].url).toBe('/api/run');
  });

  it('knows unknown results', async () => {
    const { api } = fakeApi(() => refusal(404, 'unknown_result'));
    await expect(api.result(9)).rejects.toMatchObject({ code: 'unknown_result' });
  });
});
