// A Vite plugin that writes `licenses.json` next to the built UI: every
// package from node_modules that ends up in the bundle, plus the extra
// items given (such as the fonts in `public/`), each with its licence and
// licence texts, for the about page. The format is that of the service's
// `/api/about/licenses`: identical texts are kept once, in `texts`.
//
// It also fails the build when a package of the bundle states no licence,
// one the policy does not allow, or comes without a licence file, as
// `cargo deny` does for the crates (`deny.toml`).

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import type { Plugin } from 'vite';
import type { LicensedPackage, LicenseList } from '../src/lib/about.ts';

/** Something shipped that is not a package of node_modules. */
export interface ExtraItem {
  name: string;
  version?: string;
  license: string;
  repository?: string;
  /** Licence files, by the path they are read from. */
  files: string[];
}

/** Which licences the packages of the bundle may have: the SPDX ids
 * allowed for every package, and more for single packages by name; and
 * licence files of single packages below their top folder, by their path
 * in the package, which are shipped too (the build fails without them). */
export interface LicensePolicy {
  allow: string[];
  exceptions?: Record<string, string[]>;
  files?: Record<string, string[]>;
}

/** Whether the SPDX expression `license` is allowed by `allowed`: with
 * `OR`, one of the choices is enough; with `AND`, every part must be. An
 * expression it cannot read is not allowed. */
export function licenseAllowed(license: string, allowed: ReadonlySet<string>): boolean {
  const expression = license.trim().replace(/^\((.*)\)$/, '$1');
  if (/[()]/.test(expression)) return false;
  return expression
    .split(/ OR /)
    .some((choice) => choice.split(/ AND /).every((id) => allowed.has(id.trim())));
}

/** What is wrong with a package of the bundle under `policy`; empty if
 * nothing. */
export function licenseProblems(
  item: Omit<LicensedPackage, 'files'>,
  fileCount: number,
  policy: LicensePolicy,
): string[] {
  const problems: string[] = [];
  const name = `${item.name}${item.version === null ? '' : `@${item.version}`}`;
  if (item.license === null) {
    problems.push(`${name}: its package.json states no licence`);
  } else {
    const allowed = new Set([...policy.allow, ...(policy.exceptions?.[item.name] ?? [])]);
    if (!licenseAllowed(item.license, allowed)) {
      problems.push(`${name}: its licence ${item.license} is not allowed`);
    }
  }
  if (fileCount === 0) problems.push(`${name}: it comes without a licence file`);
  return problems;
}

/** The folder of the package from node_modules that a module of the
 * bundle comes from, or `null` for the app's own modules. */
export function packageDir(moduleId: string): string | null {
  const id = moduleId.replace(/\\/g, '/').split('?')[0];
  if (id.startsWith('\0')) return null;
  const marker = '/node_modules/';
  const at = id.lastIndexOf(marker);
  if (at < 0) return null;
  const parts = id.slice(at + marker.length).split('/');
  const length = parts[0].startsWith('@') ? 2 : 1;
  if (parts.length <= length) return null;
  return id.slice(0, at + marker.length) + parts.slice(0, length).join('/');
}

/** Whether a file name looks like a licence or notice. */
export function isLicenseFile(name: string): boolean {
  return /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(name);
}

/** The repository's address from a package.json's `repository`. */
export function repositoryUrl(repository: unknown): string | null {
  const raw =
    typeof repository === 'string'
      ? repository
      : typeof repository === 'object' && repository !== null && 'url' in repository
        ? String(repository.url)
        : null;
  if (raw === null) return null;
  return raw
    .replace(/^git\+/, '')
    .replace(/^git:\/\//, 'https://')
    .replace(/^github:/, 'https://github.com/')
    .replace(/\.git$/, '');
}

/** Collects the list, keeping identical texts once. */
export class LicenseCollector {
  readonly #packages: LicensedPackage[] = [];
  readonly #texts: string[] = [];
  readonly #index = new Map<string, number>();

  add(item: Omit<LicensedPackage, 'files'>, files: { name: string; text: string }[]) {
    this.#packages.push({
      ...item,
      files: files.map(({ name, text }) => {
        const normal = text.replace(/\r\n/g, '\n');
        let at = this.#index.get(normal);
        if (at === undefined) {
          at = this.#texts.push(normal) - 1;
          this.#index.set(normal, at);
        }
        return { name, text: at };
      }),
    });
  }

  list(): LicenseList {
    const packages = [...this.#packages].sort(
      (a, b) => a.name.localeCompare(b.name) || (a.version ?? '').localeCompare(b.version ?? ''),
    );
    return { packages, texts: [...this.#texts] };
  }
}

/** The licence files of the package in `dir`: those at its top, then
 * those of `further` (paths in the package), named by their path; and
 * which of `further` are missing. */
export function licenseFiles(
  dir: string,
  further: readonly string[],
): { files: { name: string; text: string }[]; missing: string[] } {
  const files = readdirSync(dir)
    .filter((name) => isLicenseFile(name) && statSync(join(dir, name)).isFile())
    .sort()
    .map((name) => ({ name, text: readFileSync(join(dir, name), 'utf8') }));
  const missing: string[] = [];
  for (const path of further) {
    const file = join(dir, ...path.split('/'));
    if (existsSync(file) && statSync(file).isFile()) {
      files.push({ name: path, text: readFileSync(file, 'utf8') });
    } else {
      missing.push(path);
    }
  }
  return { files, missing };
}

function readPackage(
  dir: string,
  policy: LicensePolicy,
): {
  item: Omit<LicensedPackage, 'files'>;
  files: { name: string; text: string }[];
  missing: string[];
} {
  const json = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8')) as Record<
    string,
    unknown
  >;
  const { files, missing } = licenseFiles(dir, policy.files?.[String(json.name)] ?? []);
  return {
    item: {
      name: String(json.name),
      version: typeof json.version === 'string' ? json.version : null,
      license: typeof json.license === 'string' ? json.license : null,
      repository: repositoryUrl(json.repository),
    },
    files,
    missing,
  };
}

/** The plugin: `extra` for what is shipped besides the packages of the
 * bundle, `policy` for the licences those packages may have. */
export function licenses(extra: ExtraItem[], policy: LicensePolicy): Plugin {
  return {
    name: 'slotpilot-licenses',
    apply: 'build',
    generateBundle(_options, bundle) {
      const dirs = new Set<string>();
      for (const file of Object.values(bundle)) {
        if (file.type !== 'chunk') continue;
        for (const id of Object.keys(file.modules)) {
          const dir = packageDir(id);
          if (dir !== null && existsSync(join(dir, 'package.json'))) dirs.add(dir);
        }
      }
      const collector = new LicenseCollector();
      const problems: string[] = [];
      for (const dir of dirs) {
        const { item, files, missing } = readPackage(dir, policy);
        problems.push(...licenseProblems(item, files.length, policy));
        for (const path of missing) {
          problems.push(`${item.name}: its licence file ${path} is missing`);
        }
        collector.add(item, files);
      }
      if (problems.length > 0) {
        this.error(
          `licences of the bundled packages (policy in vite.config.ts):\n${problems.sort().join('\n')}`,
        );
      }
      for (const item of extra) {
        collector.add(
          {
            name: item.name,
            version: item.version ?? null,
            license: item.license,
            repository: item.repository ?? null,
          },
          item.files.map((path) => ({
            name: path.replace(/^.*[\\/]/, ''),
            text: readFileSync(path, 'utf8'),
          })),
        );
      }
      this.emitFile({
        type: 'asset',
        fileName: 'licenses.json',
        source: JSON.stringify(collector.list()),
      });
    },
  };
}
