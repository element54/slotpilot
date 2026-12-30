import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { Api, Evening, Series } from './lib/api';
import { translate, type Translate } from './lib/i18n';
import SeriesPackageBar from './SeriesPackageBar.svelte';

const t: Translate = (key, params) => translate('en', key, params);

const bar = (...status: Evening['status'][]) =>
  render(SeriesPackageBar, {
    props: {
      series: { id: 3 } as Series,
      days: status.map((each) => ({ status: each }) as Evening),
      api: {} as Api,
      failed: String,
      onimport: () => {},
      t,
    },
  }).body;

describe('exporting the package of a series', () => {
  it('says that it holds personal data', () => {
    const body = bar('done', 'planned');
    expect(body).toContain(t('series_package.export_hint'));
    expect(body).not.toMatch(/<button[^>]*disabled/);
  });

  it('waits for the race day under way, and says so', () => {
    const body = bar('done', 'under_way');
    expect(body).toContain(t('series_package.export_under_way'));
    expect(body).toMatch(/<button[^>]*disabled/);
  });
});
