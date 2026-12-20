import { describe, expect, it } from 'vitest';
import { ApiError } from './errors';
import { fakeApi, json, refusal } from './testApi';

describe('Api', () => {
  it('reads where the browser stands', async () => {
    const { api, calls } = fakeApi(() => json(200, { state: 'setup' }));
    expect(await api.me()).toEqual({ state: 'setup' });
    expect(calls[0].url).toBe('/api/me');
    expect(calls[0].init.method).toBe('GET');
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

  it('knows that admins cannot delete themselves', async () => {
    const { api } = fakeApi(() => refusal(409, 'own_account'));
    expect(await api.deleteUser(1).catch((e: ApiError) => e.code)).toBe('own_account');
  });
});
