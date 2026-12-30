<script lang="ts">
  // The table of a series: its race days as columns, each linking to its
  // result, dropped results struck through. On the page of the series and
  // on that of each of its race days (`round`), whose column stands out.
  import type { SeriesDetail } from './lib/api';
  import { shownName } from './lib/driverNames';
  import type { Translate } from './lib/i18n';
  import { pageUrl } from './lib/menu';
  import { cellText, roundLabel } from './lib/series';

  let {
    detail,
    round: own = null,
    t,
  }: { detail: SeriesDetail; round?: number | null; t: Translate } = $props();

  const shown = $derived(detail.series);
  const resultHref = (id: number) => pageUrl('results', { kind: 'view', id: String(id) });
</script>

{#if detail.table.rows.length === 0}
  <p class="muted">{t('series.no_results')}</p>
{:else}
  <div class="table-frame">
    <table class="standings">
      <thead>
        <tr>
          <th class="num">{t('results.column.position')}</th>
          <th>{t(shown.kind === 'teams' ? 'series.team' : 'results.column.driver')}</th>
          <th class="num">{t('series.total')}</th>
          {#each shown.rounds as round, index (round.id)}
            <th class="num">
              {#if round.race !== null}
                <a class="title" href={resultHref(round.race)}>
                  {roundLabel(round, index, t)}
                </a>
              {:else}
                {roundLabel(round, index, t)}
              {/if}
            </th>
          {/each}
        </tr>
      </thead>
      <tbody>
        {#each detail.table.rows as row (row.competitor.id)}
          <tr>
            <td class="num">{row.place}.</td>
            <td>{shownName(row.competitor)}</td>
            <td class="num total">{row.total}</td>
            {#each row.cells as cell, index (index)}
              <td
                class="num"
                class:dropped={cell.dropped}
                class:own={shown.rounds[index]?.id === own}
                title={cell.bonus > 0 ? t('series.with_bonus', { points: cell.bonus }) : undefined}
              >
                {#if cell.dropped}<s>{cellText(cell)}</s>{:else}{cellText(cell)}{/if}
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="hint">{t('series.legend')}</p>
{/if}

<style>
  .total,
  .own {
    font-weight: 700;
  }

  .dropped {
    color: var(--muted);
  }

  @media print {
    table {
      break-inside: avoid;
    }
  }
</style>
