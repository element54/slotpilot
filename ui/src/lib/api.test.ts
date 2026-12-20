import { describe, expect, it } from 'vitest';
import {
  Api,
  ApiError,
  apiErrorText,
  ERRORS_URL,
  extensionExportUrl,
  extensionFileUrl,
  failureText,
  printLogoUrl,
  problemCode,
  qrUrl,
  resultExportUrl,
  voicesFor,
  withDevice,
  type BrowserSettings,
  type CertificateLayout,
  type LayoutChange,
  type LayoutDetail,
  type Voice,
} from './api';
import { starterLayout, type LayoutFile } from './blockLayouts/format';
import { translate } from './i18n';
import type { TrackFile } from './profiles';

interface Call {
  url: string;
  init: RequestInit;
}

/** An Api whose requests are recorded and answered with `response`. */
function fakeApi(response: (url: string) => Response | Promise<Response>) {
  const calls: Call[] = [];
  const api = new Api(async (url, init) => {
    calls.push({ url: String(url), init: init ?? {} });
    return response(String(url));
  });
  return { api, calls };
}

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

/** A refusal as the service sends it: a problem whose `type` names `code`. */
const refusal = (status: number, code: string, more: Record<string, unknown> = {}) =>
  new Response(
    JSON.stringify({
      type: `${ERRORS_URL}#${code}`,
      title: 'Refused',
      status,
      detail: 'What the code means.',
      ...more,
    }),
    { status, headers: { 'Content-Type': 'application/problem+json' } },
  );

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

  it('asks for statistics with the period and track as the query', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    await api.statistics({});
    await api.statistics({ from: '2026-01-01T00:00:00Z', track: 'home club' });
    await api.driverStatistics(7, { to: '2026-02-01T00:00:00Z' });
    await api.carStatistics(3, {});
    await api.teamStatistics(4, { track: 'home' });
    await api.duel(7, 8, { track: 'home' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/statistics',
      'GET /api/statistics?from=2026-01-01T00%3A00%3A00Z&track=home+club',
      'GET /api/statistics/drivers/7?to=2026-02-01T00%3A00%3A00Z',
      'GET /api/statistics/cars/3',
      'GET /api/statistics/teams/4?track=home',
      'GET /api/statistics/duel?first=7&second=8&track=home',
    ]);
  });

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

  it('reads the certificate designs and chooses one of them', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    await api.certificateDesigns();
    await api.certificateDesign('club frame');
    await api.setCertificateSettings({ design: 'club-frame' });
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/certificate-designs',
      'GET /api/certificate-designs/club%20frame',
      'PUT /api/settings/certificates',
    ]);
    expect(JSON.parse(String(calls[2].init.body))).toEqual({ design: 'club-frame' });
  });

  it('makes and changes certificate designs', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const frame = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const font = new Blob(['wOF2']);
    const design: CertificateLayout = {
      page: 'landscape',
      paper: '#ffffff',
      background: { file: 'images/frame.svg' },
      fonts: [],
      fields: [],
    };
    await api.createCertificateDesign('Club frame');
    await api.createCertificateDesign('Gala', 'club frame');
    await api.updateCertificateDesign('club frame', { name: 'Club', design });
    await api.putCertificateFile('club', 'images/frame.svg', frame);
    await api.putCertificateFile('club', 'fonts/club serif-0.woff2', font);
    await api.deleteCertificateFile('club', 'images/frame.svg');
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'POST /api/certificate-designs',
      'POST /api/certificate-designs',
      'PUT /api/certificate-designs/club%20frame',
      'PUT /api/certificate-designs/club/files/images/frame.svg',
      'PUT /api/certificate-designs/club/files/fonts/club%20serif-0.woff2',
      'DELETE /api/certificate-designs/club/files/images/frame.svg',
    ]);
    expect(JSON.parse(String(calls[0].init.body))).toEqual({ name: 'Club frame' });
    expect(JSON.parse(String(calls[1].init.body))).toEqual({
      name: 'Gala',
      copy_of: 'club frame',
    });
    expect(JSON.parse(String(calls[2].init.body))).toEqual({ name: 'Club', design });
    expect(calls[3].init.body).toBe(frame);
    expect(calls[3].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(calls[4].init.headers).toEqual({ 'Content-Type': 'application/octet-stream' });
    const refused = fakeApi(() =>
      refusal(400, 'certificate_design_invalid', {
        reason: 'missing_file',
        field: 'design.background.file',
        file: 'images/frame.svg',
      }),
    );
    const error = (await refused.api
      .deleteCertificateFile('club', 'images/frame.svg')
      .catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('certificate_design_invalid');
    expect(error.details).toEqual({
      reason: 'missing_file',
      field: 'design.background.file',
      file: 'images/frame.svg',
    });
  });

  it('reads, makes and changes layouts and switches them', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const sponsor = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    const layout = starterLayout();
    await api.layouts();
    await api.layout('club tv/layout');
    await api.viewPackages();
    await api.createLayout({ name: 'Club TV' });
    await api.createLayout({ name: 'Copy', copy_of: 'club tv/layout' });
    await api.createLayout({ name: 'Given', layout });
    await api.updateLayout('club tv/layout', { name: 'Club', layout });
    await api.putLayoutFile('club/tv', 'images/sponsor logo.svg', sponsor);
    await api.deleteLayoutFile('club/tv', 'images/sponsor logo.svg');
    await api.setExtensionEnabled('club tv/layout', false);
    // A layout's id is two parts of the address, each encoded.
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'GET /api/layouts',
      'GET /api/layouts/club%20tv/layout',
      'GET /api/views',
      'POST /api/layouts',
      'POST /api/layouts',
      'POST /api/layouts',
      'PUT /api/layouts/club%20tv/layout',
      'PUT /api/layouts/club/tv/files/images/sponsor%20logo.svg',
      'DELETE /api/layouts/club/tv/files/images/sponsor%20logo.svg',
      'PUT /api/extensions/club%20tv/parts/layout/enabled',
    ]);
    const bodies = calls.map((call) =>
      typeof call.init.body === 'string' ? JSON.parse(call.init.body) : call.init.body,
    );
    expect(bodies[3]).toEqual({ name: 'Club TV' });
    expect(bodies[4]).toEqual({ name: 'Copy', copy_of: 'club tv/layout' });
    expect(bodies[5]).toEqual({ name: 'Given', layout });
    expect(bodies[6]).toEqual({ name: 'Club', layout });
    expect(bodies[7]).toBe(sponsor);
    expect(calls[7].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
    expect(bodies[9]).toEqual({ enabled: false });
  });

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

  it('gives layouts in the shape of the layout format', () => {
    // Checked by the compiler: what the service gives is a `LayoutFile`
    // of the UI, and a `LayoutFile` is what the service takes.
    const read = (detail: LayoutDetail): LayoutFile => detail.layout;
    const sent = (layout: LayoutFile): LayoutChange => ({ name: 'Club', layout });
    const detail: LayoutDetail = {
      id: 'club',
      name: 'Club',
      version: '1.0.0',
      enabled: true,
      own: true,
      layout: starterLayout() as LayoutDetail['layout'],
      files: {},
      other_files: [],
    };
    expect(sent(read(detail)).layout).toEqual(starterLayout());
  });

  it('reads the run under way', async () => {
    const { api, calls } = fakeApi(() => refusal(404, 'no_run'));
    await expect(api.run()).rejects.toMatchObject({ code: 'no_run' });
    expect(calls[0].url).toBe('/api/run');
  });

  it('asks for the pins a device named when last seen', async () => {
    const known = { device_id: 'F00D', pins: [], seen_at_s: 1 };
    const { api, calls } = fakeApi(() => json(200, known));
    expect(await api.knownPins({ track: 'club 1' })).toEqual(known);
    await api.knownPins({ device: 'F00D' });
    expect(calls.map((call) => call.url)).toEqual([
      '/api/diagnostics/pins?track=club+1',
      '/api/diagnostics/pins?device=F00D',
    ]);
  });

  it('knows unknown results', async () => {
    const { api } = fakeApi(() => refusal(404, 'unknown_result'));
    await expect(api.result(9)).rejects.toMatchObject({ code: 'unknown_result' });
  });

  it('reads the codes of the sign-up while it is open, and nothing while closed', async () => {
    const open = fakeApi(() => json(200, { key: 'k3y', wifi_name: 'Club' }));
    expect(await open.api.signupCodes()).toEqual({ key: 'k3y', wifi_name: 'Club' });
    expect(open.calls[0].url).toBe('/api/signup/codes');
    const closed = fakeApi(() => refusal(410, 'signup_closed'));
    expect(await closed.api.signupCodes()).toBeNull();
    const failed = fakeApi(() => refusal(500, 'internal'));
    await expect(failed.api.signupCodes()).rejects.toMatchObject({ code: 'internal' });
  });

  it('reads the voices of the speech output', async () => {
    const voices: Voice[] = [{ id: 'espeak-ng', language: null, engine: 'espeak-ng' }];
    const { api, calls } = fakeApi(() => json(200, { voices }));
    expect(await api.voices()).toEqual(voices);
    expect(calls[0].url).toBe('/api/speech/voices');
  });

  it('knows the preset and speech errors', async () => {
    const { api } = fakeApi(() => refusal(404, 'unknown_preset'));
    await expect(api.preset('gone')).rejects.toMatchObject({ code: 'unknown_preset' });
  });

  it('reads where the browser stands', async () => {
    const { api, calls } = fakeApi(() => json(200, { state: 'setup' }));
    expect(await api.me()).toEqual({ state: 'setup' });
    expect(calls[0].url).toBe('/api/me');
    expect(calls[0].init.method).toBe('GET');
  });

  it('sends JSON bodies', async () => {
    const user = { id: 1, name: 'Anna', role: 'admin' };
    const { api, calls } = fakeApi(() => json(200, { state: 'logged_in', user }));
    expect(await api.login('Anna', 'secret-1')).toEqual({ state: 'logged_in', user });
    expect(calls[0]).toEqual({
      url: '/api/login',
      init: {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: 'Anna', password: 'secret-1' }),
        credentials: 'same-origin',
      },
    });
  });

  it('uses the user endpoints', async () => {
    const { api, calls } = fakeApi(() => new Response(null, { status: 204 }));
    await api.deleteUser(3);
    await api.logout();
    await api.changePassword('old-password', 'new-password');
    await api.setPassword(4, 'set-by-admin');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'DELETE /api/users/3',
      'POST /api/logout',
      'PUT /api/me/password',
      'PUT /api/users/4/password',
    ]);
    expect(calls[2].init.body).toBe(
      JSON.stringify({ current_password: 'old-password', new_password: 'new-password' }),
    );
    expect(calls[3].init.body).toBe(JSON.stringify({ password: 'set-by-admin' }));
  });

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

  it('reads and saves the speech settings', async () => {
    const saved = {
      output: 'browser' as const,
      muted: ['fastest_lap'],
      pronunciations: {},
      short: [],
      prepare: true,
      voices: { de: 'espeak-ng' },
      engines: { piper: true, espeak: true },
    };
    const { api, calls } = fakeApi(() => json(200, saved));
    expect(await api.speechSettings()).toEqual(saved);
    const choice = {
      output: 'browser' as const,
      muted: ['fastest_lap'],
      pronunciations: {},
      short: [],
      prepare: true,
      voices: { de: 'espeak-ng' },
    };
    await api.setSpeechSettings(choice);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/settings/speech',
      'PUT /api/settings/speech',
    ]);
    expect(calls[1].init.body).toBe(JSON.stringify(choice));
  });

  it('fetches spoken text and says why it failed', async () => {
    const wav = new Response(new Blob(['RIFF']), { status: 200 });
    const { api, calls } = fakeApi(() => wav);
    const blob = await api.speak('de', 'de_DE-x-low', 'Start!');
    expect(await blob.text()).toBe('RIFF');
    expect(calls[0].url).toBe('/api/speech?lang=de&voice=de_DE-x-low&text=Start%21');
    const busy = fakeApi(() => refusal(503, 'speech_busy')).api;
    await expect(busy.speak('de', null, 'x')).rejects.toMatchObject({ code: 'speech_busy' });
  });

  it('reads how a download just started goes', async () => {
    const started = { id: 'de_DE-x-low', state: 'running', done_bytes: 0, total_bytes: 9 };
    const { api } = fakeApi(() => json(202, started));
    expect(await api.downloadVoice('de_DE-x-low')).toEqual(started);
  });

  it('installs and removes Piper voices', async () => {
    const { api, calls } = fakeApi((url) =>
      url.endsWith('/catalog') ? json(200, { voices: [] }) : json(200, {}),
    );
    expect(await api.voiceCatalog()).toEqual([]);
    await api.installedVoices();
    await api.downloadVoice('de_DE-thorsten-medium');
    const model = new File(['m'], 'de_DE-x-low.onnx');
    const config = new File(['{}'], 'de_DE-x-low.onnx.json');
    await api.uploadVoice(model, config);
    await api.deleteVoice('de_DE-x-low');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/settings/speech/catalog',
      'GET /api/settings/speech/installed',
      'POST /api/settings/speech/voices/de_DE-thorsten-medium/download',
      'POST /api/settings/speech/voices/upload',
      'DELETE /api/settings/speech/voices/de_DE-x-low',
    ]);
    const form = calls[3].init.body as FormData;
    expect((form.get('model') as File).name).toBe('de_DE-x-low.onnx');
    expect((form.get('config') as File).name).toBe('de_DE-x-low.onnx.json');
  });

  it('knows a voice that cannot speak its language', async () => {
    const { api } = fakeApi(() => refusal(404, 'unknown_voice'));
    await expect(
      api.setSpeechSettings({
        output: 'auto',
        muted: [],
        pronunciations: {},
        short: [],
        prepare: true,
        voices: { de: 'gone' },
      }),
    ).rejects.toMatchObject({ code: 'unknown_voice' });
  });

  it('explains the allowed session lifetime', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    expect(apiErrorText(new ApiError('invalid_lifetime'), t)).toBe(
      'A login must last from 1 to 720 hours.',
    );
  });

  it('knows a session lifetime out of range', async () => {
    const { api } = fakeApi(() => refusal(400, 'invalid_lifetime'));
    await expect(
      api.setSettings({ session_lifetime_h: 0, open_race_control: false }),
    ).rejects.toMatchObject({
      code: 'invalid_lifetime',
    });
  });

  it('knows that admins cannot delete themselves', async () => {
    const { api } = fakeApi(() => refusal(409, 'own_account'));
    expect(await api.deleteUser(1).catch((e: ApiError) => e.code)).toBe('own_account');
  });

  it('manages drivers and cars', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    await api.drivers();
    await api.createDriver({
      first_name: 'Anna',
      last_name: null,
      short_name: 'ANN',
      spoken_name: null,
    });
    await api.updateDriver(2, {
      first_name: 'Anna',
      last_name: 'Berg',
      short_name: 'ANN',
      spoken_name: 'Anna',
    });
    await api.cars();
    const car = {
      name: 'BMW',
      maker: null,
      model: null,
      scale: 32,
      class: null,
    };
    await api.createCar(car);
    await api.updateCar(5, car);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/drivers',
      'POST /api/drivers',
      'PUT /api/drivers/2',
      'GET /api/cars',
      'POST /api/cars',
      'PUT /api/cars/5',
    ]);
    expect(calls[4].init.body).toBe(JSON.stringify(car));
  });

  it('deletes drivers, cars and photos', async () => {
    const { api, calls } = fakeApi(() => new Response(null, { status: 204 }));
    await api.deleteDriver(2);
    await api.deleteCar(5);
    await api.deletePhoto(2);
    await api.deleteCarPhoto(5);
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'DELETE /api/drivers/2',
      'DELETE /api/cars/5',
      'DELETE /api/drivers/2/photo',
      'DELETE /api/cars/5/photo',
    ]);
  });

  it('manages track and race profiles', async () => {
    const { api, calls } = fakeApi(() => json(200, []));
    const track = {
      format: 'slotpilot.track',
      version: 2,
      name: 'Club',
      grid: 'past_line',
      devices: [{ id: 'sim', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
      lanes: [{ color: '#3b82f6', min_lap_s: 1.5 }],
    } as const;
    const race = {
      format: 'slotpilot.race',
      version: 1,
      name: 'Sprint',
      mode: { kind: 'laps', laps: 5 },
      finish: 'each_driver',
      pause: { running_lap: 'continue', race_clock: 'runs' },
    } as const;
    await api.tracks();
    await api.createTrack({ ...track, devices: [...track.devices], lanes: [...track.lanes] });
    await api.updateTrack('my club', {
      ...track,
      devices: [...track.devices],
      lanes: [...track.lanes],
    });
    await api.deleteTrack('club');
    await api.races();
    await api.createRace(race);
    await api.updateRace('sprint', race);
    await api.deleteRace('a/b');
    await api.track('standard');
    await api.race('laps-10');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'GET /api/tracks',
      'POST /api/tracks',
      'PUT /api/tracks/my%20club',
      'DELETE /api/tracks/club',
      'GET /api/races',
      'POST /api/races',
      'PUT /api/races/sprint',
      'DELETE /api/races/a%2Fb',
      'GET /api/tracks/standard',
      'GET /api/races/laps-10',
    ]);
    expect(calls[5].init.body).toBe(JSON.stringify(race));
  });

  it('uploads, removes, copies and exports track logos', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const logo = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    await api.uploadTrackLogo('my club', logo);
    await api.deleteTrackLogo('a/b');
    await api.exportTrack('my club');
    const track = {
      format: 'slotpilot.track',
      version: 2,
      name: 'Copy',
      grid: 'past_line',
      devices: [{ id: 'sim', name: 'Simulator', main: true, connection: { kind: 'simulator' } }],
      lanes: [{ color: '#3b82f6', min_lap_s: 1.5 }],
    } satisfies TrackFile;
    await api.createTrack(track, 'my club');
    expect(calls.map((c) => `${c.init.method} ${c.url}`)).toEqual([
      'PUT /api/tracks/my%20club/logo',
      'DELETE /api/tracks/a%2Fb/logo',
      'GET /api/tracks/my%20club/export.json',
      'POST /api/tracks?logo_from=my%20club',
    ]);
    expect(calls[0].init.body).toBe(logo);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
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

  it('knows why a profile cannot be deleted', async () => {
    const { api } = fakeApi(() => refusal(409, 'profile_in_use'));
    expect(await api.deleteRace('laps-10').catch((e: ApiError) => e.code)).toBe('profile_in_use');
  });

  it('uploads photos as they are, with their type', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const photo = new Blob(['png'], { type: 'image/png' });
    await api.uploadPhoto(2, photo);
    expect(calls[0].url).toBe('/api/drivers/2/photo');
    expect(calls[0].init.method).toBe('PUT');
    expect(calls[0].init.body).toBe(photo);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'image/png' });
    const drawing = new Blob(['<svg/>'], { type: 'image/svg+xml' });
    await api.uploadCarPhoto(5, drawing);
    expect(calls[1].url).toBe('/api/cars/5/photo');
    expect(calls[1].init.method).toBe('PUT');
    expect(calls[1].init.body).toBe(drawing);
    expect(calls[1].init.headers).toEqual({ 'Content-Type': 'image/svg+xml' });
  });

  it('uploads and removes winner melodies of drivers and teams as they are', async () => {
    const { api, calls } = fakeApi(() => json(200, {}));
    const melody = new Blob(['ID3'], { type: 'audio/mpeg' });
    await api.uploadMelody(2, melody);
    await api.uploadTeamMelody(4, melody);
    await api.deleteMelody(2);
    await api.deleteTeamMelody(4);
    expect(calls.map((call) => `${call.init.method} ${call.url}`)).toEqual([
      'PUT /api/drivers/2/melody',
      'PUT /api/teams/4/melody',
      'DELETE /api/drivers/2/melody',
      'DELETE /api/teams/4/melody',
    ]);
    expect(calls[0].init.body).toBe(melody);
    expect(calls[0].init.headers).toEqual({ 'Content-Type': 'audio/mpeg' });
  });

  it('turns refusals into errors with their code', async () => {
    const { api } = fakeApi(() => refusal(429, 'too_many_attempts', { retry_after_s: 4 }));
    const error = await api.login('Anna', 'wrong').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).code).toBe('too_many_attempts');
    expect((error as ApiError).retryAfterS).toBe(4);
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

  it('keeps the reason, file and field of a refusal', async () => {
    const { api } = fakeApi(() =>
      refusal(400, 'extension_invalid', { reason: 'forbidden_file', file: 'app.js' }),
    );
    const error = (await api.uploadExtension(new Blob()).catch((e: unknown) => e)) as ApiError;
    expect(error.code).toBe('extension_invalid');
    expect(error.details).toEqual({ reason: 'forbidden_file', file: 'app.js' });
    const plain = fakeApi(() => refusal(409, 'builtin_theme', { reason: 7 }));
    const other = (await plain.api
      .deleteExtension('standard')
      .catch((e: unknown) => e)) as ApiError;
    expect(other.code).toBe('builtin_theme');
    expect(other.details).toEqual({});
  });

  it('knows the codes of requests the service cannot take at all', async () => {
    for (const code of ['too_large', 'not_found', 'method_not_allowed', 'bad_request']) {
      const { api } = fakeApi(() => refusal(400, code));
      expect(await api.me().catch((e: ApiError) => e.code)).toBe(code);
    }
  });

  it('reads the code from the type of the problem', async () => {
    const { api } = fakeApi(() =>
      refusal(404, 'unknown_driver', { detail: 'No driver 7.', file: 'a.json' }),
    );
    expect(await api.me().catch((e: ApiError) => e.code)).toBe('unknown_driver');
    const foreign = fakeApi(
      () =>
        new Response(JSON.stringify({ type: 'https://example.com/errors#unknown_driver' }), {
          status: 404,
        }),
    );
    expect(await foreign.api.me().catch((e: ApiError) => e.code)).toBe('internal');
    const old = fakeApi(() => json(404, { error: 'unknown_driver' }));
    expect(await old.api.me().catch((e: ApiError) => e.code)).toBe('internal');
  });

  it('reports unreadable refusals as internal and lost connections as network', async () => {
    const broken = fakeApi(() => new Response('oops', { status: 502 }));
    expect(await broken.api.me().catch((e: ApiError) => e.code)).toBe('internal');
    const offline = fakeApi(() => {
      throw new TypeError('Failed to fetch');
    });
    expect(await offline.api.me().catch((e: ApiError) => e.code)).toBe('network');
  });
});

describe('problemCode', () => {
  it('takes the code after the address of the errors page', () => {
    expect(problemCode({ type: `${ERRORS_URL}#too_many_attempts` })).toBe('too_many_attempts');
    expect(problemCode({ type: `${ERRORS_URL}#internal` })).toBe('internal');
  });

  it('reads a foreign, unknown or missing type as internal', () => {
    for (const body of [
      { type: 'https://example.com/problems#not_found' },
      { type: `${ERRORS_URL}#no_such_code` },
      { type: ERRORS_URL },
      { type: 'about:blank' },
      { type: 4 },
      { error: 'not_found' },
      {},
      null,
      'not_found',
    ]) {
      expect(problemCode(body), JSON.stringify(body)).toBe('internal');
    }
  });
});

describe('apiErrorText', () => {
  it('explains the error in the language, with its details', () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    expect(apiErrorText(new ApiError('too_many_attempts', 4), t)).toBe(
      'Too many failed attempts. Try again in 4 s.',
    );
    expect(apiErrorText(new ApiError('password_too_short'), t)).toBe(
      'The password needs at least 8 characters.',
    );
    expect(apiErrorText(new Error('boom'), t)).toBe('Something went wrong in the service.');
  });

  it('says which rule a refused profile breaks, as the service has it', async () => {
    const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
      translate('en', key, params);
    const { api } = fakeApi(() =>
      refusal(400, 'invalid_profile', { detail: 'laps must be at least 1' }),
    );
    const error = await api.updateRace('club', {} as never).catch((e: unknown) => e);
    expect(apiErrorText(error, t)).toBe(
      'The profile is invalid. The service says: laps must be at least 1',
    );
    expect(apiErrorText(new ApiError('invalid_profile'), t)).toBe('The profile is invalid.');
  });
});

describe('voicesFor', () => {
  it('offers the voices of the language and those that speak every language', () => {
    const voices: Voice[] = [
      { id: 'de_DE-a', language: 'de', engine: 'piper' },
      { id: 'en_GB-b', language: 'en', engine: 'piper' },
      { id: 'espeak-ng', language: null, engine: 'espeak-ng' },
    ];
    expect(voicesFor(voices, 'de').map((v) => v.id)).toEqual(['de_DE-a', 'espeak-ng']);
  });
});

describe('qrUrl', () => {
  it('asks the service for the QR code of a link', () => {
    expect(qrUrl('http://track.local:8080/preset/tv')).toBe(
      '/api/qr?text=http%3A%2F%2Ftrack.local%3A8080%2Fpreset%2Ftv',
    );
  });
});

describe('withDevice', () => {
  it('names a found device by its link, the track profile device by nothing', () => {
    expect(withDevice('/api/controller', null)).toBe('/api/controller');
    expect(withDevice('/api/controller/key', 'serial:/dev/ttyACM0')).toBe(
      '/api/controller/key?device=serial%3A%2Fdev%2FttyACM0',
    );
  });

  it('adds further query parameters', () => {
    expect(withDevice('/api/controller', null, { brief: 'true' })).toBe(
      '/api/controller?brief=true',
    );
    expect(withDevice('/api/controller', 'tcp:7C1F', { brief: 'true' })).toBe(
      '/api/controller?device=tcp%3A7C1F&brief=true',
    );
  });
});

describe('failureText', () => {
  const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate('en', key, params);

  it('explains the failure', () => {
    let asked = 0;
    expect(failureText(new ApiError('unknown_result'), t, () => asked++)).toBe(
      apiErrorText(new ApiError('unknown_result'), t),
    );
    expect(asked).toBe(0);
  });

  it('asks to check the login when it is no longer valid', () => {
    let asked = 0;
    failureText(new ApiError('unauthorized'), t, () => asked++);
    expect(asked).toBe(1);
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
