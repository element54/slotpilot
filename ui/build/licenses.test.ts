import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  isLicenseFile,
  licenseFiles,
  LicenseCollector,
  licenseAllowed,
  licenseProblems,
  packageDir,
  repositoryUrl,
} from './licenses.ts';

describe('packageDir', () => {
  it('finds the package of a module in node_modules, also with pnpm', () => {
    expect(
      packageDir('/app/ui/node_modules/.pnpm/svelte@5.1.0/node_modules/svelte/src/index.js'),
    ).toBe('/app/ui/node_modules/.pnpm/svelte@5.1.0/node_modules/svelte');
    expect(packageDir('/app/ui/node_modules/@lucide/svelte/dist/icons/x.svelte?x=1')).toBe(
      '/app/ui/node_modules/@lucide/svelte',
    );
    expect(packageDir('C:\\app\\ui\\node_modules\\libheif-js\\wasm-bundle.js')).toBe(
      'C:/app/ui/node_modules/libheif-js',
    );
  });

  it('leaves out the app and virtual modules', () => {
    expect(packageDir('/app/ui/src/App.svelte')).toBeNull();
    expect(packageDir('\0vite/preload-helper.js')).toBeNull();
  });
});

describe('isLicenseFile', () => {
  it('knows licence and notice files', () => {
    for (const name of ['LICENSE', 'LICENSE.md', 'license.txt', 'LICENCE', 'COPYING', 'NOTICE']) {
      expect(isLicenseFile(name)).toBe(true);
    }
    expect(isLicenseFile('README.md')).toBe(false);
    expect(isLicenseFile('package.json')).toBe(false);
  });
});

describe('repositoryUrl', () => {
  it('turns the forms of package.json into a web address', () => {
    expect(repositoryUrl('github:sveltejs/svelte')).toBe('https://github.com/sveltejs/svelte');
    expect(
      repositoryUrl({ type: 'git', url: 'git+https://github.com/lucide-icons/lucide.git' }),
    ).toBe('https://github.com/lucide-icons/lucide');
    expect(repositoryUrl(undefined)).toBeNull();
  });
});

describe('LicenseCollector', () => {
  it('keeps identical texts once and sorts by name', () => {
    const collector = new LicenseCollector();
    collector.add({ name: 'zeta', version: '1.0.0', license: 'MIT', repository: null }, [
      { name: 'LICENSE', text: 'MIT text\r\n' },
    ]);
    collector.add({ name: 'alpha', version: '2.0.0', license: 'MIT', repository: null }, [
      { name: 'LICENSE', text: 'MIT text\n' },
      { name: 'NOTICE', text: 'notice' },
    ]);
    expect(collector.list()).toEqual({
      packages: [
        {
          name: 'alpha',
          version: '2.0.0',
          license: 'MIT',
          repository: null,
          files: [
            { name: 'LICENSE', text: 0 },
            { name: 'NOTICE', text: 1 },
          ],
        },
        {
          name: 'zeta',
          version: '1.0.0',
          license: 'MIT',
          repository: null,
          files: [{ name: 'LICENSE', text: 0 }],
        },
      ],
      texts: ['MIT text\n', 'notice'],
    });
  });
});

describe('licenseAllowed', () => {
  const allowed = new Set(['MIT', 'Apache-2.0', 'ISC']);

  it('takes a licence on the list, and one choice of several', () => {
    expect(licenseAllowed('MIT', allowed)).toBe(true);
    expect(licenseAllowed('(MIT OR GPL-3.0)', allowed)).toBe(true);
    expect(licenseAllowed('GPL-3.0 OR Apache-2.0', allowed)).toBe(true);
    expect(licenseAllowed('MIT AND ISC', allowed)).toBe(true);
  });

  it('refuses a licence off the list, a part of AND off it, and what it cannot read', () => {
    expect(licenseAllowed('GPL-3.0', allowed)).toBe(false);
    expect(licenseAllowed('MIT AND GPL-3.0', allowed)).toBe(false);
    expect(licenseAllowed('MIT OR (ISC AND GPL-3.0)', allowed)).toBe(false);
    expect(licenseAllowed('', allowed)).toBe(false);
  });
});

describe('licenseProblems', () => {
  const policy = { allow: ['MIT'], exceptions: { heif: ['LGPL-3.0'] } };
  const item = (name: string, license: string | null) => ({
    name,
    version: '1.0.0',
    license,
    repository: null,
  });

  it('finds nothing wrong with an allowed licence and its file', () => {
    expect(licenseProblems(item('svelte', 'MIT'), 1, policy)).toEqual([]);
    expect(licenseProblems(item('heif', 'LGPL-3.0'), 1, policy)).toEqual([]);
  });

  it('names a licence not allowed, also one allowed only for another package', () => {
    expect(licenseProblems(item('other', 'LGPL-3.0'), 1, policy)).toEqual([
      'other@1.0.0: its licence LGPL-3.0 is not allowed',
    ]);
  });

  it('names a package without a licence or without a licence file', () => {
    expect(licenseProblems(item('bare', null), 0, policy)).toEqual([
      'bare@1.0.0: its package.json states no licence',
      'bare@1.0.0: it comes without a licence file',
    ]);
  });
});

describe('licenseFiles', () => {
  it('reads the licence files at the top and those named further down', () => {
    const dir = mkdtempSync(join(tmpdir(), 'slotpilot-licenses-'));
    try {
      mkdirSync(join(dir, 'lib'));
      writeFileSync(join(dir, 'LICENSE'), 'top');
      writeFileSync(join(dir, 'README.md'), 'readme');
      writeFileSync(join(dir, 'lib', 'LICENSE'), 'inner');
      expect(licenseFiles(dir, ['lib/LICENSE'])).toEqual({
        files: [
          { name: 'LICENSE', text: 'top' },
          { name: 'lib/LICENSE', text: 'inner' },
        ],
        missing: [],
      });
      expect(licenseFiles(dir, [])).toEqual({
        files: [{ name: 'LICENSE', text: 'top' }],
        missing: [],
      });
      expect(licenseFiles(dir, ['gone/COPYING']).missing).toEqual(['gone/COPYING']);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
