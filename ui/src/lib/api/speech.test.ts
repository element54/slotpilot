import { describe, expect, it } from 'vitest';
import { type Voice, voicesFor } from './speech';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads the voices of the speech output', async () => {
    const voices: Voice[] = [{ id: 'espeak-ng', language: null, engine: 'espeak-ng' }];
    const { api, calls } = fakeApi(() => json(200, { voices }));
    expect(await api.voices()).toEqual(voices);
    expect(calls[0].url).toBe('/api/speech/voices');
  });

  it('reads and saves the speech settings', async () => {
    const saved = {
      speak: true,
      entries: [{ id: 'piper', on: true, language: null, kind: 'piper', voice: null }],
      fallback_after_s: 3,
      muted: ['fastest_lap'],
      pronunciations: {},
      short: [],
      prepare: true,
      engines: { piper: true, espeak: true },
      paused: [{ entry: 'piper', language: 'de', seconds: 42 }],
    };
    const { api, calls } = fakeApi(() => json(200, saved));
    expect(await api.speechSettings()).toEqual(saved);
    const choice = {
      speak: true,
      entries: [{ id: 'browser', on: true, language: null, kind: 'browser' as const }],
      fallback_after_s: 3,
      muted: ['fastest_lap'],
      pronunciations: {},
      short: [],
      prepare: true,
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

  it('asks an entry of the speech table and says why it did not speak', async () => {
    const wav = () => new Response(new Blob(['RIFF']), { status: 200 });
    const { api, calls } = fakeApi(wav);
    const { signal } = new AbortController();
    const request = { entry: 'piper-2', language: 'de', text: 'A & B', once: false, last: false };
    expect(await (await api.speakEntry(request, signal)).text()).toBe('RIFF');
    await api.speakEntry({ ...request, once: true, last: true }, signal);
    expect(calls.map((call) => call.url)).toEqual([
      '/api/speech?lang=de&entry=piper-2&text=A+%26+B',
      '/api/speech?lang=de&entry=piper-2&text=A+%26+B&once=1&last=1',
    ]);
    expect(calls[0].init.signal).toBe(signal);
    const late = fakeApi(() => refusal(503, 'speech_failed', { reason: 'timeout' })).api;
    await expect(late.speakEntry(request, signal)).rejects.toMatchObject({
      code: 'speech_failed',
      details: { reason: 'timeout' },
    });
    const gone = fakeApi(() => Promise.reject(new TypeError('offline'))).api;
    await expect(gone.speakEntry(request, signal)).rejects.toMatchObject({ code: 'network' });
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
        speak: true,
        entries: [{ id: 'piper', on: true, language: 'de', kind: 'piper', voice: 'gone' }],
        fallback_after_s: 3,
        muted: [],
        pronunciations: {},
        short: [],
        prepare: true,
      }),
    ).rejects.toMatchObject({ code: 'unknown_voice' });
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
