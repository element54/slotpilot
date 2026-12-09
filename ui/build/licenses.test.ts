import { describe, expect, it } from 'vitest';
import { isLicenseFile, LicenseCollector, packageDir, repositoryUrl } from './licenses.ts';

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
