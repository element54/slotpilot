<script lang="ts">
  // A race in heats for race control: the standings over all heats, once
  // there are any, and folded those per round. For a narrow column: the
  // times stand below the name.
  import LapsCount from './LapsCount.svelte';
  import { placeText } from './lib/bracket';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { entrantName, entrantOf } from './lib/meeting';
  import type { Meeting, MeetingStanding } from './lib/protocol';
  import { spreadText } from './lib/views/standings';

  let {
    meeting,
    metreDigits,
    t,
  }: {
    meeting: Meeting;
    /** With how many digits metre laps are written (`runMetreLapDigits`). */
    metreDigits: number;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  /** Rounds shown on their own: only when there is more than one. */
  const rounds = $derived(meeting.rounds.length > 1 ? meeting.rounds : []);
</script>

{#snippet table(standings: MeetingStanding[])}
  <div class="table-frame compact">
    <table>
      <thead>
        <tr>
          <th>{t('column.position')}</th>
          <th>{t('setup.driver')}</th>
          <th class="num">{t('meeting.heats_driven')}</th>
          <th class="num">{t('column.laps')}</th>
        </tr>
      </thead>
      <tbody>
        {#each standings as standing, index (standing.driver)}
          <tr>
            <td class="position">
              {standing.place ? placeText(standing.place.from, standing.place.to) : index + 1}
            </td>
            <td class="driver">
              {name(standing.driver)}
              {#if standing.finalist}<span class="badge">{t('meeting.finalist')}</span>{/if}
              <span class="cell-detail">
                <!-- A consistency race places by the spread over the heats. -->
                {[
                  ...(standing.consistency
                    ? [`${t('column.spread')} ${spreadText(standing.consistency)}`]
                    : []),
                  `${t('meeting.time')} ${formatLapTime(standing.time_ms)}`,
                  `${t('column.best')} ${formatLapTime(standing.best_lap_ms)}`,
                ].join(' · ')}
              </span>
            </td>
            <td class="num">{standing.heats}</td>
            <td class="num laps">
              <LapsCount
                laps={standing.laps}
                metreLap={standing.metre_laps}
                digits={metreDigits}
                {t}
              />
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#if meeting.standings.length > 0}
  <section class="panel wide">
    <h2>{t('meeting.standings')}</h2>
    {@render table(meeting.standings)}
    {#each rounds as round (round.round)}
      <details class="fold">
        <summary>{t(`meeting.round.${round.round}`)}</summary>
        {@render table(round.standings)}
      </details>
    {/each}
  </section>
{/if}

<style>
  h2 {
    font-size: var(--text-xl);
  }

  summary {
    font-weight: 600;
  }

  /* The names take the room the figures leave beside the lanes. */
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

  .badge {
    font-size: var(--text-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .position,
  .laps {
    font-weight: 800;
  }
</style>
