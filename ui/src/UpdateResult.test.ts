import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import UpdateResult from './UpdateResult.svelte';
import type { UpdateCheck, UpdatePackage } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const base = 'https://github.com/element54/slotpilot/releases';

const file = (kind: UpdatePackage['kind'], name: string): UpdatePackage => ({
  kind,
  name,
  url: `${base}/download/v0.4.0/${name}`,
  size_bytes: 25_200_000,
});

const release = (version: string, notes: string) => ({
  version,
  published_at: '2026-12-23T10:00:00Z',
  notes,
  url: `${base}/tag/v${version}`,
});

const newer: UpdateCheck = {
  current: '0.2.0',
  releases: [release('0.4.0', '### Racing\n\n- **ui:** <b>Faster</b>'), release('0.3.0', '')],
  installation: 'windows_setup',
  packages: [file('windows_setup', 'setup.exe')],
  checksums_url: `${base}/download/v0.4.0/SHA256SUMS`,
};

const html = (change: Partial<UpdateCheck> = {}) =>
  render(UpdateResult, { props: { found: { ...newer, ...change }, t, language: 'en' } }).body;

describe('what the check for a new version found', () => {
  it('says when this is the newest version', () => {
    const body = html({ releases: [], packages: [], checksums_url: null });
    expect(body).toContain('SlotPilot 0.2.0 is the newest version.');
    expect(body).not.toContain('<a');
  });

  it('links the package, the release, the checksums, the backup and the handbook', () => {
    const body = html();
    expect(body).toContain('SlotPilot 0.4.0 is available (published Dec 23, 2026).');
    expect(body).toContain('Windows installer (25.2 MB)');
    const links = [...body.matchAll(/<a[^>]* href="([^"]*)"/g)].map((match) => match[1]);
    expect(links).toEqual([
      `${base}/download/v0.4.0/setup.exe`,
      `${base}/tag/v0.4.0`,
      `${base}/download/v0.4.0/SHA256SUMS`,
      '/backup',
      '/docs/operations/updates.html',
    ]);
    for (const [link] of body.matchAll(/<a[^>]* href="https:[^>]*>/g)) {
      expect(link).toContain('target="_blank"');
      expect(link).toContain('rel="noreferrer"');
    }
  });

  it('shows the changes of every newer version, their HTML as text', () => {
    const body = html();
    expect(body.indexOf('Changes in 0.4.0')).toBeLessThan(body.indexOf('Changes in 0.3.0'));
    expect(body).toMatch(/<h4[^>]*>.*Racing.*<\/h4>/s);
    expect(body).toContain('&lt;b>Faster&lt;/b>');
    expect(body).toContain('No changes are described.');
  });

  it('says so when a package has to be chosen, or two are needed, or there is none', () => {
    expect(html()).toContain(t('update.package'));
    const packages = [file('deb_desktop', 'desktop.deb'), file('deb', 'service.deb')];
    expect(html({ installation: null, packages })).toContain(t('update.choose'));
    expect(html({ installation: 'deb_desktop', packages })).toContain(t('update.both_packages'));
    const none = html({ installation: 'arch', packages: [] });
    expect(none).toContain(t('update.no_package'));
    expect(none).toContain(`${base}/tag/v0.4.0`);
    expect(none).not.toContain('SHA256SUMS');
  });
});
