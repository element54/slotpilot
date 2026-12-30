import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import Connection from './Connection.svelte';
import { translate, type Translate } from './lib/i18n';

const t: Translate = (key, params) => translate('en', key, params);
const shown = (of: { id: number; connected: boolean } | undefined) =>
  render(Connection, { props: { t, of, onrelease: async () => {} } }).body;

describe('the connection with another track', () => {
  it('is said with what releasing it means', () => {
    const body = shown({ id: 1, connected: true });
    expect(body).toContain(t('series_package.connected'));
    expect(body).toContain(t('series_package.release'));
  });

  it('is not spoken of where there is none', () => {
    expect(shown({ id: 1, connected: false })).not.toContain('<button');
    expect(shown(undefined)).not.toContain('<button');
  });
});
