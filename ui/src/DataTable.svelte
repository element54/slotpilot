<!-- A table over the whole width of a list page: a search over the rows,
     headings that sort, buttons of the page beside the search, and rows
     that open on a click. The logic is in lib/table.ts. -->
<script lang="ts" generics="T">
  import type { Snippet } from 'svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { ariaSort, nextSort, opensRow, tableRows, type Column, type Sort } from './lib/table';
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
    /** The rows are still being loaded: says so instead of `empty`. */
    loading?: boolean;
    /** What narrows the rows given besides the search, after it, and what
     * is done with the rows shown, which it gets. */
    filter?: Snippet<[readonly T[]]>;
    /** Buttons of the page, beside the search. */
    toolbar?: Snippet;
    /** Classes of a row, e.g. to grey it out. */
    rowClass?: (row: T) => string;
    /** Opens a row, e.g. its detail page: a click anywhere on the row
     * calls it, but not one on a link, button or field in it or one that
     * ends selecting text. The keyboard and the middle button use the link
     * in one of the row's cells, so a row that opens needs one (or a
     * button that does the same) and gets no tab stop of its own. */
    rowOpen?: (row: T) => void;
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
    loading = false,
    filter,
    toolbar,
    rowClass,
    rowOpen,
    initialSort = null,
    search = true,
  }: Props = $props();

  // svelte-ignore state_referenced_locally
  let sort = $state<Sort | null>(initialSort);
  let query = $state('');

  const locale =
    (typeof document === 'undefined' ? '' : document.documentElement.lang) || undefined;

  /** A click on `row`: opens it if `opensRow` says so. */
  function clicked(event: MouseEvent, row: T) {
    const target = event.target instanceof Element ? event.target : null;
    if (rowOpen && opensRow(event, target, window.getSelection()?.toString() ?? '')) rowOpen(row);
  }
  const shown = $derived(tableRows(rows, columns, sort, search ? query : '', locale ?? 'en'));
</script>

<div class="data-table">
  {#if search || filter || toolbar}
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
      {@render filter?.(shown)}
      {#if toolbar}
        <div class="tools">{@render toolbar()}</div>
      {/if}
    </div>
  {/if}

  {#if rows.length === 0 && loading}
    <p class="muted" role="status">{t('state.loading')}</p>
  {:else if rows.length === 0}
    <p class="muted">{empty}</p>
  {:else if shown.length === 0}
    <p class="muted">{t('table.no_match')}</p>
  {:else}
    <div class="table-frame">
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
            <!-- The keyboard opens a row with the link in its cells (see `rowOpen`). -->
            <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
            <tr
              class={[rowClass?.(row), rowOpen && 'opens']}
              onclick={rowOpen ? (event) => clicked(event, row) : undefined}
            >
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
    /* Also on a panel, whose labels stand above their field. */
    flex-direction: row;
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
    margin: 0;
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
    position: relative;
  }

  /* A target larger than the text, for fingers, within its cell. */
  .sort::after {
    content: '';
    position: absolute;
    inset: -8px -6px;
  }

  :global(.compact) .sort::after {
    inset-block: -4px;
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
</style>
