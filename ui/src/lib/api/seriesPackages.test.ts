import { describe, expect, it } from 'vitest';
import { seriesPackageFileUrl } from './seriesPackages';
import { fakeApi, refusal } from './testApi';

describe('the package of a series', () => {
  it('comes under the name the service gives it', async () => {
    const { api, calls } = fakeApi(
      () =>
        new Response('zip', {
          headers: {
            'Content-Disposition': 'attachment; filename="slotpilot-series-winter-cup.zip"',
          },
        }),
    );
    const { file, name } = await api.seriesPackage(3);
    expect(calls[0]).toMatchObject({ url: '/api/series/3/package', init: { method: 'POST' } });
    expect(name).toBe('slotpilot-series-winter-cup.zip');
    expect(await file.text()).toBe('zip');
  });

  it('is refused while a race day is under way', async () => {
    const { api } = fakeApi(() => refusal(409, 'series_under_way'));
    await expect(api.seriesPackage(3)).rejects.toMatchObject({ code: 'series_under_way' });
  });

  it('serves its photos below the upload', () => {
    expect(seriesPackageFileUrl('u 1', 'photos/a b.jpg')).toBe(
      '/api/series-packages/u%201/photos/a%20b.jpg',
    );
  });
});
