<!-- A table over the whole width of a list page: a search over the rows,
     headings that sort, and buttons of the page beside the search. The
     logic is in lib/table.ts. -->
<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { ariaSort, nextSort, tableRows, type Column, type Sort } from './lib/table';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import ChevronUp from '@lucide/svelte/icons/chevron-up';
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
  import Search from '@lucide/svelte/icons/search';

  interface Props {
    rows: readonly T[];
    columns: readonly Column<T>[];
    /** A key unique to each row. */
    key: (row: T) => string | number;
    /** The content of one cell. */
    cell: Snippet<[T, Column<T>]>;
    t: (key: MessageKey, params?: Params) => string;
    /** What the table holds, for screen readers. */
    label: string;
    /** Shown instead of the table while there are no rows at all. */
    empty: string;
    /** Buttons of the page, beside the search. */
    toolbar?: Snippet;
    /** Classes of a row, e.g. to grey it out. */
    rowClass?: (row: T) => string;
    /** The sort the table starts with; `null`: the rows as given. */
    initialSort?: Sort | null;
    /** Whether to offer the search. */
    search?: boolean;
  }

  let {
    rows,
    columns,
    key,
    cell,
    t,
    label,
    empty,
    toolbar,
    rowClass,
    initialSort = null,
    search = true,
  }: Props = $props();

  // svelte-ignore state_referenced_locally
  let sort = $state<Sort | null>(initialSort);
  let query = $state('');

  const locale = document.documentElement.lang || undefined;
  const shown = $derived(tableRows(rows, columns, sort, search ? query : '', locale ?? 'en'));
</script>

<div class="data-table">
  {#if search || toolbar}
    <div class="bar">
      {#if search}
        <label class="search">
          <Search />
          <input
            type="search"
            bind:value={query}
            placeholder={t('table.search')}
            aria-label={t('table.search')}
            disabled={rows.length === 0}
          />
        </label>
        {#if query.trim() !== '' && rows.length > 0}
          <span class="muted">{t('table.count', { shown: shown.length, total: rows.length })}</span>
        {/if}
      {/if}
      {#if toolbar}
        <div class="tools">{@render toolbar()}</div>
      {/if}
    </div>
  {/if}

  {#if rows.length === 0}
    <p class="muted">{empty}</p>
  {:else if shown.length === 0}
    <p class="muted">{t('table.no_match')}</p>
  {:else}
    <div class="scroll">
      <table aria-label={label}>
        <thead>
          <tr>
            {#each columns as column (column.id)}
              <th
                scope="col"
                class:num={column.numeric}
                aria-sort={column.sort ? ariaSort(sort, column.id) : undefined}
              >
                {#if column.sort && column.label}
                  <button
                    type="button"
                    class="sort"
                    title={t('table.sort_by', { column: column.label })}
                    onclick={() => (sort = nextSort(sort, column.id))}
                  >
                    {column.label}
                    <span class="arrow" aria-hidden="true">
                      {#if sort?.column !== column.id}
                        <ChevronsUpDown />
                      {:else if sort.direction === 'asc'}
                        <ChevronUp />
                      {:else}
                        <ChevronDown />
                      {/if}
                    </span>
                  </button>
                {:else}
                  {column.label}
                {/if}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each shown as row (key(row))}
            <tr class={rowClass?.(row)}>
              {#each columns as column (column.id)}
                <td class:num={column.numeric}>{@render cell(row, column)}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .data-table {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 12px;
    align-items: center;
  }

  .search {
    position: relative;
    flex: 0 1 320px;
    min-width: 160px;
    display: flex;
    align-items: center;
  }

  .search :global(svg.lucide) {
    position: absolute;
    left: 10px;
    color: var(--muted);
    pointer-events: none;
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding-left: 34px;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-left: auto;
  }

  .muted {
    color: var(--muted);
    margin: 0;
  }

  .scroll {
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th {
    text-align: left;
    color: var(--muted);
    font-size: 14px;
    font-weight: 600;
    white-space: nowrap;
  }

  th,
  td {
    padding: 8px 12px;
    border-bottom: 1px solid var(--border);
    vertical-align: middle;
  }

  tbody tr:last-child td {
    border-bottom: none;
  }

  /* The row under the mouse stands out. */
  tbody tr:hover td {
    background: var(--row-hover);
  }

  .num {
    text-align: right;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .sort {
    font: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    cursor: pointer;
    display: inline-flex;
    gap: 4px;
    align-items: center;
  }

  .sort:hover,
  [aria-sort='ascending'] .sort,
  [aria-sort='descending'] .sort {
    color: var(--fg);
  }

  .arrow {
    display: inline-flex;
    opacity: 0.7;
  }

  .arrow :global(svg.lucide) {
    width: 1em;
    height: 1em;
  }

  /* Row states the pages set through `rowClass`. */
  tr:global(.dim) td {
    color: var(--muted);
  }

  tr:global(.strong) td {
    font-weight: 600;
  }

  tr:global(.italic) td {
    font-style: italic;
  }

  /* Buttons in a row are smaller. */
  td :global(.row-actions) {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: end;
  }

  td :global(.row-actions button),
  td :global(.row-actions .button) {
    font-size: 14px;
    padding: 6px 10px;
  }

  td :global(.row-actions .icon-only) {
    font-size: 16px;
    padding: 6px 8px;
  }
</style>
