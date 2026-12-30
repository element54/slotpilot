<script lang="ts">
  // The overall standings of a qualifying whose drivers take turns, for race
  // control: everyone by their best lap over all groups, with the lane it
  // was driven on. For a narrow column beside the standings of the group.
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { entrantName, entrantOf } from './lib/meeting';
  import type { QualifyingPlan, Snapshot } from './lib/protocol';

  let {
    plan,
    snapshot,
    t,
  }: {
    plan: QualifyingPlan;
    snapshot: Pick<Snapshot, 'track'>;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const name = (driver: number) => {
    const entrant = entrantOf(plan, driver);
    return entrant ? entrantName(entrant) : '–';
  };
</script>

{#if plan.standings.length > 0}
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
          {#each plan.standings as standing, index (standing.driver)}
            <tr>
              <td class="position">{index + 1}</td>
              <td class="driver">
                {name(standing.driver)}
                {#if standing.disqualified}
                  <span class="muted">({t('penalty.badge.disqualified')})</span>
                {/if}
                {#if standing.lane !== null}
                  <span class="cell-detail">
                    {laneName(snapshot.track.lanes, standing.lane, t)}
                  </span>
                {/if}
              </td>
              <td class="num">
                {standing.laps}
                {#if standing.laps_deducted > 0}
                  <span class="cell-detail">
                    {t('penalty.badge.laps', { count: standing.laps_deducted })}
                  </span>
                {/if}
              </td>
              <td class="num">{formatLapTime(standing.best_lap_ms)}</td>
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
