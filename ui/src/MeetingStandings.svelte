<script lang="ts">
  // A race in heats for race control: the standings over all heats and per
  // round, once there are any.
  import { lapsWithMetreLap } from './lib/metreLaps';
  import { placeText } from './lib/bracket';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { entrantName, entrantOf } from './lib/meeting';
  import type { Meeting, MeetingStanding } from './lib/protocol';
  import { spreadText } from './lib/views/standings';

  let {
    meeting,
    t,
  }: {
    meeting: Meeting;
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
  <!-- A consistency race places by the spread over the heats. -->
  {@const spread = standings.some((standing) => standing.consistency)}
  <div class="table-frame">
    <table>
      <thead>
        <tr>
          <th>{t('column.position')}</th>
          <th>{t('setup.driver')}</th>
          <th class="num">{t('column.laps')}</th>
          <th class="num">{t('meeting.time')}</th>
          <th class="num">{t('column.best')}</th>
          <th class="num">{t('meeting.heats_driven')}</th>
          {#if spread}<th class="num">{t('column.spread')}</th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each standings as standing, index (standing.driver)}
          <tr>
            <td class="position">
              {standing.place ? placeText(standing.place.from, standing.place.to) : index + 1}
            </td>
            <td>
              {name(standing.driver)}
              {#if standing.finalist}<span class="badge">{t('meeting.finalist')}</span>{/if}
            </td>
            <td class="num">{lapsWithMetreLap(standing.laps, standing.metre_laps)}</td>
            <td class="num">{formatLapTime(standing.time_ms)}</td>
            <td class="num">{formatLapTime(standing.best_lap_ms)}</td>
            <td class="num">{standing.heats}</td>
            {#if spread}
              <td class="num">
                {standing.consistency ? spreadText(standing.consistency) : '–'}
              </td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#if meeting.standings.length > 0}
  <section class="standings">
    <h2 class="section-head">{t('meeting.standings')}</h2>
    {@render table(meeting.standings)}
    {#each rounds as round (round.round)}
      <h2 class="section-head">{t(`meeting.round.${round.round}`)}</h2>
      {@render table(round.standings)}
    {/each}
  </section>
{/if}

<style>
  .standings {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .badge {
    font-size: var(--text-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .position {
    font-weight: 800;
  }
</style>
