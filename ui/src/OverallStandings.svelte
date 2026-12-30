<script lang="ts">
  // The standings of everyone for race control where the drivers take turns,
  // in a qualifying over all groups or in a practice: by their best lap,
  // with the lane it was driven on, and in practice who is on a lane now.
  // For a narrow column beside the standings of the lanes.
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import type { OverallRow } from './lib/overallStandings';

  let {
    rows,
    t,
  }: {
    rows: OverallRow[];
    t: (key: MessageKey, params?: Params) => string;
  } = $props();
</script>

{#if rows.length > 0}
  <section class="panel wide">
    <h2>{t('meeting.standings')}</h2>
    <div class="table-frame compact">
      <table>
        <thead>
          <tr>
            <th>{t('column.position')}</th>
            <th>{t('setup.driver')}</th>
            <th class="num">{t('column.laps')}</th>
            <th class="num">{t('column.best')}</th>
          </tr>
        </thead>
        <tbody>
          {#each rows as row, index (index)}
            <tr>
              <td class="position">{index + 1}</td>
              <td class="driver">
                {row.name}
                {#if row.disqualified}
                  <span class="muted">({t('penalty.badge.disqualified')})</span>
                {/if}
                {#if row.lane !== null || row.driving}
                  <span class="cell-detail">
                    {row.lane ?? ''}
                    {#if row.driving}<span class="tag">{t('practice.driving')}</span>{/if}
                  </span>
                {/if}
              </td>
              <td class="num">
                {row.laps}
                {#if row.struck > 0}
                  <span class="cell-detail">{t('penalty.badge.laps', { count: row.struck })}</span>
                {/if}
              </td>
              <td class="num">{formatLapTime(row.best_lap_ms)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
{/if}

<style>
  h2 {
    font-size: var(--text-xl);
  }

  /* The names take the room the figures leave. */
  .driver {
    width: 100%;
    overflow-wrap: anywhere;
  }

  .table-frame.compact th,
  .table-frame.compact td {
    padding-inline: 6px;
  }

  th.num {
    font-family: inherit;
  }

  .table-frame.compact th:first-child,
  .table-frame.compact td:first-child {
    padding-left: 10px;
    white-space: nowrap;
  }

  .table-frame.compact th:last-child,
  .table-frame.compact td:last-child {
    padding-right: 10px;
  }
</style>
