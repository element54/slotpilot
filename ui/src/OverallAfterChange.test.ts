import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { translate, type Translate } from './lib/i18n';
import type { OverallAfterChange as Overall } from './lib/api';
import OverallAfterChange from './OverallAfterChange.svelte';

const t: Translate = (key, params) => translate('en', key, params);

const shown = (overall: Overall) =>
  render(OverallAfterChange, { props: { overall, onopen: () => {}, t } }).body;

describe('what became of the overall result', () => {
  it('says that it was worked out anew, with a link to it', () => {
    const body = shown({ id: 12, worked_out: true, reason: null });
    expect(body).toContain(t('results.overall_worked_out'));
    expect(body).toContain('class="success');
    expect(body).toMatch(/href="[^"]*\/12\/view"/);
  });

  it('says why it was not', () => {
    const missing = shown({ id: 12, worked_out: false, reason: 'heats_missing' });
    expect(missing).toContain(t('results.overall_heats_missing'));
    expect(missing).toContain('class="warning');
    const other = shown({ id: 12, worked_out: false, reason: 'does_not_fit' });
    expect(other).toContain(t('results.overall_does_not_fit'));
    expect(other).toMatch(/href="[^"]*\/12\/view"/);
  });
});
