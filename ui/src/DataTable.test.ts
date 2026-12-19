import { render } from 'svelte/server';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import DataTable from './DataTable.svelte';
import { translate, type MessageKey } from './lib/i18n';
import type { Column } from './lib/table';

const t = (key: MessageKey) => translate('en', key);

interface Row {
  id: number;
  name: string;
}

const columns: Column<Row>[] = [{ id: 'name', label: 'Name', sort: (row) => row.name }];
const rows: Row[] = [
  { id: 1, name: 'Anna' },
  { id: 2, name: 'Bert' },
];

const cell = createRawSnippet((row: () => Row) => ({
  render: () => `<span>${row().name}</span>`,
}));

/** The table as HTML, with `rowOpen` if given. */
function html(rowOpen?: (row: Row) => void): string {
  return render(DataTable<Row>, {
    props: { rows, columns, key: (row) => row.id, cell, t, label: 'Runs', empty: '', rowOpen },
  }).body;
}

/** The opening tags of the body's rows. */
function bodyRows(body: string): string[] {
  const tbody = /<tbody>([\s\S]*)<\/tbody>/.exec(body)?.[1] ?? '';
  return [...tbody.matchAll(/<tr\b[^>]*>/g)].map((match) => match[0]);
}

describe('DataTable', () => {
  it('marks every row as one that opens when it has a row action', () => {
    const opening = bodyRows(html(() => {}));
    expect(opening).toHaveLength(2);
    for (const row of opening) expect(row).toMatch(/class="[^"]*\bopens\b/);
  });

  it('leaves the rows plain without one', () => {
    const plain = bodyRows(html());
    expect(plain).toHaveLength(2);
    for (const row of plain) expect(row).not.toMatch(/\bopens\b/);
  });

  it('adds no tab stop to a row that opens', () => {
    for (const row of bodyRows(html(() => {}))) expect(row).not.toMatch(/tabindex/);
  });
});
