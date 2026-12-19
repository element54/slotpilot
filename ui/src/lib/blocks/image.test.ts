import { describe, expect, it } from 'vitest';
import { imageFit, imageSettings } from './image';

describe('the block image', () => {
  it('shows the image whole unless it should fill the field', () => {
    expect(imageFit({})).toBe('contain');
    expect(imageFit({ fit: 'cover' })).toBe('cover');
    expect(imageFit({ fit: 'stretch' })).toBe('contain');
    expect(imageSettings).toHaveLength(1);
  });
});
