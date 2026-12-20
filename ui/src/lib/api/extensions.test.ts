import { describe, expect, it } from 'vitest';
import { extensionExportUrl, extensionFileUrl } from './extensions';
import { fakeApi, json } from './testApi';

describe('Api', () => {
  it('reads plugins, changes their settings and reads and writes their logs', async () => {
    const { api, calls } = fakeApi((url) =>
      url.includes('/log') && !url.endsWith('/log')
        ? json(200, { entries: [{ n: 4, at: '2026-12-19T18:04:05Z', level: 'info', text: 'x' }] })
        : url.endsWith('/log')
          ? new Response(null, { status: 204 })
          : json(200, {}),
    );
    await api.plugins();
    await api.plugin('lap board/board');
    await api.setPluginSettings('lap board/board', { club: 'SRC', laps: 4, dark: true });
    const entries = await api.pluginLog('lap board/board', 3);
    await api.reportPluginError('lap board/board', {
      level: 'error',
      text: 'TypeError',
      file: 'web/board.js',
      line: 3,
    });
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'GET /api/plugins',
      'GET /api/plugins/lap%20board/board',
      'PUT /api/plugins/lap%20board/board/settings',
      'GET /api/plugins/lap%20board/board/log?after=3',
      'POST /api/plugins/lap%20board/board/log',
    ]);
    expect(entries.map((entry) => entry.n)).toEqual([4]);
    expect(JSON.parse(calls[2].init.body as string)).toEqual({ club: 'SRC', laps: 4, dark: true });
    expect(JSON.parse(calls[4].init.body as string)).toEqual({
      level: 'error',
      text: 'TypeError',
      file: 'web/board.js',
      line: 3,
    });
  });

  it('uploads, lists and deletes extension packages', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const zip = new Blob(['PK'], { type: 'application/zip' });
    await api.extensions();
    await api.uploadExtension(zip);
    await api.uploadExtension(zip, true);
    await api.deleteExtension('club colours');
    await api.setExtensionApproval('club colours', true);
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'GET /api/extensions',
      'POST /api/extensions',
      'POST /api/extensions?replace=true',
      'DELETE /api/extensions/club%20colours',
      'PUT /api/extensions/club%20colours/approval',
    ]);
    expect(JSON.parse(String(calls[4].init.body))).toEqual({ approved: true });
    expect(calls[1].init.body).toBe(zip);
    expect(calls[1].init.headers).toEqual({ 'Content-Type': 'application/zip' });
  });

  it('makes parts in the package chosen and removes them', async () => {
    const { api, calls } = fakeApi(() => json(200, { package_deleted: false }));
    await api.createTheme('Away', null, { id: 'club' });
    await api.createCertificateDesign('Frame', 'club/frame', { name: 'Club pack' });
    await api.createLayout({ name: 'Club TV', package: { id: 'club' } });
    await api.removeExtensionPart('club/club tv');
    await api.removeExtensionPart('club/away', true);
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'POST /api/themes',
      'POST /api/certificate-designs',
      'POST /api/layouts',
      'DELETE /api/extensions/club/parts/club%20tv',
      'DELETE /api/extensions/club/parts/away?delete_package=true',
    ]);
    const bodies = calls.slice(0, 3).map((call) => JSON.parse(String(call.init.body)));
    expect(bodies).toEqual([
      { name: 'Away', package: { id: 'club' } },
      { name: 'Frame', copy_of: 'club/frame', package: { name: 'Club pack' } },
      { name: 'Club TV', package: { id: 'club' } },
    ]);
  });
});

describe('extension addresses', () => {
  it('names the export and the files of a package', () => {
    expect(extensionExportUrl('slotpilot-neon')).toBe('/api/extensions/slotpilot-neon/export.zip');
    expect(extensionFileUrl('club', 'images/logo.svg')).toBe(
      '/api/extensions/club/files/images/logo.svg',
    );
    expect(extensionFileUrl('club', 'fonts/a b.woff2', '3f2a')).toBe(
      '/api/extensions/club/files/fonts/a%20b.woff2?v=3f2a',
    );
  });
});
