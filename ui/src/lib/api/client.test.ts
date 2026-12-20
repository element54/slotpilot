import { describe, expect, it } from 'vitest';
import { ApiError } from './errors';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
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

  it('turns refusals into errors with their code', async () => {
    const { api } = fakeApi(() => refusal(429, 'too_many_attempts', { retry_after_s: 4 }));
    const error = await api.login('Anna', 'wrong').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).code).toBe('too_many_attempts');
    expect((error as ApiError).retryAfterS).toBe(4);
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
