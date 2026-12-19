import { describe, expect, it } from 'vitest';
import { filesMade, freeName, pathRenames, withPaths } from './packageFiles';

describe('the files of a part made in a package', () => {
  it('finds the paths a copy got', () => {
    expect([
      ...pathRenames(['images/a.svg', 'images/b.png'], ['images/a-2.svg', 'images/b.png']),
    ]).toEqual([['images/a.svg', 'images/a-2.svg']]);
    // Paths that do not match tell nothing.
    expect(pathRenames(['images/a.svg'], []).size).toBe(0);
  });

  it('writes each path renamed anew, wherever it is named', () => {
    const renames = new Map([['images/a.svg', 'images/a-2.svg']]);
    const value = { logo: 'images/a.svg', fields: [{ file: 'images/a.svg' }, { text: 'x' }] };
    expect(withPaths(value, renames)).toEqual({
      logo: 'images/a-2.svg',
      fields: [{ file: 'images/a-2.svg' }, { text: 'x' }],
    });
    expect(withPaths(value, new Map())).toBe(value);
  });

  it('finds a free name in any case', () => {
    const taken = new Set(['images/a.svg', 'images/a-2.svg', 'license']);
    expect(freeName('images/b.svg', taken)).toBe('images/b.svg');
    expect(freeName('images/A.svg', taken)).toBe('images/A-3.svg');
    expect(freeName('LICENSE', taken)).toBe('LICENSE-2');
  });

  it('moves the files chosen off the paths of the package', () => {
    const file = { file: new Blob(), url: 'blob:x' };
    const files = filesMade(
      { saved: { 'images/a.svg': '/old/a' }, added: { 'images/new.png': file } },
      {
        files: { 'images/a-2.svg': '/new/a-2' },
        other_files: ['images/a.svg', 'images/new.png'],
      },
      ['images/a.svg'],
      ['images/a-2.svg'],
    );
    expect(files.saved).toEqual({ 'images/a-2.svg': '/new/a-2' });
    expect(files.added).toEqual({ 'images/new-2.png': file });
    expect(files.others).toEqual(['images/a.svg', 'images/new.png']);
    expect([...files.renames]).toEqual([
      ['images/a.svg', 'images/a-2.svg'],
      ['images/new.png', 'images/new-2.png'],
    ]);
  });
});
