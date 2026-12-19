import { describe, expect, it } from 'vitest';
import type { Extension } from './api';
import { ownPackages, packageTarget } from './packageChoice';

function extension(id: string, changes: Partial<Extension> = {}): Extension {
  return {
    id,
    name: id.toUpperCase(),
    version: '1.0.0',
    author: null,
    description: null,
    api: 1,
    size_bytes: 1,
    parts: [],
    counts: { themes: 1, layouts: 0, certificates: 0, plugins: 0 },
    own: true,
    plugins_approved: false,
    ...changes,
  };
}

describe('the packages a part can go into', () => {
  it('are those made here without a problem, by name', () => {
    const problem = { code: 'missing_file', detail: 'x' } as Extension['problem'];
    expect(
      ownPackages([
        extension('zeta', { name: 'Away' }),
        extension('uploaded', { own: false }),
        extension('broken', { problem }),
        extension('alpha', { name: null }),
      ]),
    ).toEqual([
      { id: 'alpha', name: 'alpha' },
      { id: 'zeta', name: 'Away' },
    ]);
  });
});

describe('the target of a choice', () => {
  it('is a new package by its name, or a package by its id', () => {
    expect(packageTarget({ kind: 'new', name: '  Club pack ' })).toEqual({ name: 'Club pack' });
    expect(packageTarget({ kind: 'existing', id: 'club' })).toEqual({ id: 'club' });
  });

  it('is none while a name or a package is missing', () => {
    expect(packageTarget({ kind: 'new', name: '  ' })).toBeNull();
    expect(packageTarget({ kind: 'existing', id: '' })).toBeNull();
  });
});
