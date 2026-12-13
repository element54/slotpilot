// The about page: what the service says about itself, and the licences of
// what SlotPilot ships, in the browser UI (`/licenses.json`, written by
// `build/licenses.ts`) and in the service (`/api/about/licenses`).

// With its extension: the UI build's own scripts (`build/licenses.ts`) read
// this file with Node's module resolution.
import type { components } from './api-types.ts';

type Schemas = components['schemas'];

/** What `GET /api/about` says. */
export type About = Schemas['About'];

/** A package as the service's list (`/api/about/licenses`) has it; in the
 * UI build's own list (`build/licenses.ts`) a package may have no version. */
export type LicensedPackage = Omit<Schemas['LicensedPackage'], 'version'> & {
  version: string | null;
};

/** A list of licences as the service and the UI build write it: identical
 * texts are kept once. */
export type LicenseList = Omit<Schemas['Licenses'], 'packages'> & {
  packages: LicensedPackage[];
};

/** A package with its licence texts. */
export interface LicenseEntry {
  name: string;
  version: string | null;
  license: string | null;
  repository: string | null;
  files: { name: string; text: string }[];
}

/** The version as shown: with the commit, if known. */
export function versionLabel(about: About): string {
  return about.commit === null ? about.version : `${about.version} (${about.commit})`;
}

/** The packages of `list` with their texts; a broken list gives none. */
export function licenseEntries(list: unknown): LicenseEntry[] {
  if (typeof list !== 'object' || list === null) return [];
  const { packages, texts } = list as Partial<LicenseList>;
  if (!Array.isArray(packages) || !Array.isArray(texts)) return [];
  return packages.map((item) => ({
    name: item.name,
    version: item.version ?? null,
    license: item.license ?? null,
    repository: item.repository ?? null,
    files: (item.files ?? []).map((file) => ({ name: file.name, text: texts[file.text] ?? '' })),
  }));
}

/** The entries whose name or licence contains `query`, ignoring case. */
export function filterLicenses(entries: LicenseEntry[], query: string): LicenseEntry[] {
  const needle = query.trim().toLowerCase();
  if (needle === '') return entries;
  return entries.filter((entry) =>
    [entry.name, entry.license ?? ''].some((text) => text.toLowerCase().includes(needle)),
  );
}
