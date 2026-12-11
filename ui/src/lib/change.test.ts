import { describe, expect, it, vi } from 'vitest';
import { changeThenReload } from './change';

const text = (reason: unknown) => `failed: ${String(reason)}`;

describe('changeThenReload', () => {
  it('reloads after a change that worked', async () => {
    const reload = vi.fn();
    expect(await changeThenReload(async () => {}, reload, text)).toEqual({ ok: true, error: null });
    expect(reload).toHaveBeenCalledOnce();
  });

  it('reloads after a change that failed too, and tells why it failed', async () => {
    const reload = vi.fn();
    const outcome = await changeThenReload(() => Promise.reject('taken'), reload, text);
    expect(outcome).toEqual({ ok: false, error: 'failed: taken' });
    expect(reload).toHaveBeenCalledOnce();
  });

  it('tells a failed reload only if the change itself worked', async () => {
    const reload = () => Promise.reject('offline');
    expect(await changeThenReload(async () => {}, reload, text)).toEqual({
      ok: true,
      error: 'failed: offline',
    });
    expect(await changeThenReload(() => Promise.reject('taken'), reload, text)).toEqual({
      ok: false,
      error: 'failed: taken',
    });
  });
});
