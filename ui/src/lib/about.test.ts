import { describe, expect, expectTypeOf, it } from 'vitest';
import { filterLicenses, licenseEntries, versionLabel, type About } from './about';
import type { components } from './api-types';

describe('About', () => {
  it('is what the specification says the service sends', () => {
    expectTypeOf<About>().toEqualTypeOf<components['schemas']['About']>();
  });
});

describe('versionLabel', () => {
  it('adds the commit when the service knows it', () => {
    expect(versionLabel({ version: '0.4.0', commit: 'abc123', repository: '' })).toBe(
      '0.4.0 (abc123)',
    );
    expect(versionLabel({ version: '0.4.0', commit: null, repository: '' })).toBe('0.4.0');
  });
});

describe('licenseEntries', () => {
  const list = {
    packages: [
      {
        name: 'axum',
        version: '0.8.1',
        license: 'MIT',
        repository: 'https://github.com/tokio-rs/axum',
        files: [{ name: 'LICENSE', text: 0 }],
      },
      {
        name: 'ring',
        version: '0.17.0',
        license: 'Apache-2.0 AND ISC',
        repository: null,
        files: [],
      },
    ],
    texts: ['MIT text'],
  };

  it('puts the texts in place', () => {
    expect(licenseEntries(list)).toEqual([
      {
        name: 'axum',
        version: '0.8.1',
        license: 'MIT',
        repository: 'https://github.com/tokio-rs/axum',
        files: [{ name: 'LICENSE', text: 'MIT text' }],
      },
      {
        name: 'ring',
        version: '0.17.0',
        license: 'Apache-2.0 AND ISC',
        repository: null,
        files: [],
      },
    ]);
  });

  it('gives none for anything that is not a list', () => {
    expect(licenseEntries(null)).toEqual([]);
    expect(licenseEntries({ packages: [] })).toEqual([]);
    expect(licenseEntries('<!doctype html>')).toEqual([]);
  });

  it('filters by name and licence, ignoring case', () => {
    const entries = licenseEntries(list);
    expect(filterLicenses(entries, 'AXUM').map((entry) => entry.name)).toEqual(['axum']);
    expect(filterLicenses(entries, 'isc').map((entry) => entry.name)).toEqual(['ring']);
    expect(filterLicenses(entries, '  ')).toHaveLength(2);
  });
});
