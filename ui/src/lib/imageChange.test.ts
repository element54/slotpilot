import { describe, expect, it } from 'vitest';
import { applyImageChange, keepImage, shownImage, type ImageChange } from './imageChange';

describe('shownImage', () => {
  it('shows the saved image until another is chosen or it is removed', () => {
    expect(shownImage('/api/cars/1/photo?v=1', keepImage)).toBe('/api/cars/1/photo?v=1');
    expect(shownImage(null, keepImage)).toBeNull();
    const chosen: ImageChange = { kind: 'new', image: new Blob(), url: 'blob:x' };
    expect(shownImage('/api/cars/1/photo?v=1', chosen)).toBe('blob:x');
    expect(shownImage('/api/cars/1/photo?v=1', { kind: 'remove' })).toBeNull();
  });
});

describe('applyImageChange', () => {
  const calls: string[] = [];
  const target = {
    upload: async (image: Blob) => void calls.push(`upload ${image.size}`),
    remove: async () => void calls.push('remove'),
  };

  it('uploads a new image, removes one taken away and leaves one kept', async () => {
    calls.length = 0;
    await applyImageChange(keepImage, true, target);
    await applyImageChange({ kind: 'new', image: new Blob(['abc']), url: 'blob:x' }, false, target);
    await applyImageChange({ kind: 'remove' }, true, target);
    // Nothing to remove where there was none.
    await applyImageChange({ kind: 'remove' }, false, target);
    expect(calls).toEqual(['upload 3', 'remove']);
  });
});
