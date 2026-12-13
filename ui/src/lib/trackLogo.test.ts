import { describe, expect, it } from 'vitest';
import { keepImage, type ImageChange } from './imageChange';
import { logoPlan } from './trackLogo';

describe('logoPlan', () => {
  const chosen: ImageChange = { kind: 'new', image: new Blob(), url: 'blob:x' };
  const logo = '/api/tracks/club/logo?v=1';
  const editing = { editing: 'club', copyOf: null };
  const copying = { editing: null, copyOf: 'club' };
  const fresh = { editing: null, copyOf: null };

  it('changes the logo of the profile edited as the form says', () => {
    expect(logoPlan(editing, logo, keepImage)).toEqual({ logoFrom: null, hadLogo: true });
    expect(logoPlan(editing, null, chosen)).toEqual({ logoFrom: null, hadLogo: false });
  });

  it('gives a copy the logo of the original unless another is chosen or it is removed', () => {
    expect(logoPlan(copying, logo, keepImage)).toEqual({ logoFrom: 'club', hadLogo: false });
    expect(logoPlan(copying, logo, chosen).logoFrom).toBeNull();
    expect(logoPlan(copying, logo, { kind: 'remove' })).toEqual({
      logoFrom: null,
      hadLogo: false,
    });
    // An original without a logo has none to give.
    expect(logoPlan(copying, null, keepImage).logoFrom).toBeNull();
  });

  it('gives a new profile only the logo chosen', () => {
    expect(logoPlan(fresh, null, keepImage)).toEqual({ logoFrom: null, hadLogo: false });
    expect(logoPlan(fresh, null, chosen)).toEqual({ logoFrom: null, hadLogo: false });
  });
});
