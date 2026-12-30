import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import ImportedMark from './ImportedMark.svelte';
import type { Role } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const shown = (result: { imported?: boolean; data_import?: number | null }, role: Role | null) =>
  render(ImportedMark, { props: { result, role, t } }).body;

describe('the mark of an imported result', () => {
  it('is not on one driven here', () => {
    expect(shown({ imported: false, data_import: null }, 'admin')).not.toContain('imported');
  });

  it('leads to the data import only for whoever may see it', () => {
    const result = { imported: true, data_import: 3 };
    expect(shown(result, 'admin')).toMatch(/<a[^>]*class="tag"/);
    const plain = shown(result, null);
    expect(plain).toMatch(/<span class="tag">imported/);
    expect(plain).not.toContain('<a');
  });

  it('leads nowhere on one from a series package or a result file', () => {
    const body = shown({ imported: true }, 'admin');
    expect(body).toMatch(/<span class="tag">imported/);
    expect(body).not.toContain('<a');
  });
});
