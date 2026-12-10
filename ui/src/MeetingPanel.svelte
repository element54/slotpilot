<script lang="ts">
  // A race in heats for race control: the heat plan with the heat under
  // way or next, and the standings over all heats and per round.
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { entrantName, entrantOf, heatStatus, heatTitle } from './lib/meeting';
  import type { Lane, Meeting, MeetingStanding, RaceStatus } from './lib/protocol';

  let {
    meeting,
    state,
    lanes,
    t,
  }: {
    meeting: Meeting;
    state: RaceStatus;
    lanes: Lane[];
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const laneNumber = (number: number) => t('lane.name', { number });
  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  const title = (index: number) => {
    const { key, params } = heatTitle(meeting.heats, index);
    return t(key, params);
  };
  /** Rounds shown on their own: only when there is more than one. */
  const rounds = $derived(meeting.rounds.length > 1 ? meeting.rounds : []);
</script>

{#snippet table(standings: MeetingStanding[])}
  <table>
    <thead>
      <tr>
        <th>{t('column.position')}</th>
        <th>{t('setup.driver')}</th>
        <th class="number">{t('column.laps')}</th>
        <th class="number">{t('meeting.time')}</th>
        <th class="number">{t('column.best')}</th>
        <th class="number">{t('meeting.heats_driven')}</th>
      </tr>
    </thead>
    <tbody>
      {#each standings as standing, index (standing.driver)}
        <tr>
          <td class="position">{index + 1}</td>
          <td>
            {name(standing.driver)}
            {#if standing.finalist}<span class="badge">{t('meeting.finalist')}</span>{/if}
          </td>
          <td class="number">{standing.laps}</td>
          <td class="number">{formatLapTime(standing.time_ms)}</td>
          <td class="number">{formatLapTime(standing.best_lap_ms)}</td>
          <td class="number">{standing.heats}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<section class="meeting">
  <h2>{t('meeting.plan')}</h2>
  {#if meeting.heats.length === 0}
    <p class="hint">{t('meeting.no_entrants')}</p>
  {/if}
  <ol class="heats">
    {#each meeting.heats as heat, index (index)}
      {@const status = heatStatus(meeting, index, state)}
      <li class="heat heat-{status}">
        <div class="heat-title">
          <span>{title(index)}</span>
          {#if status !== 'planned'}
            <span class="badge">{t(`meeting.status.${status}`)}</span>
          {/if}
        </div>
        <ul>
          {#each heat.seats as seat (seat.lane)}
            <li style:--lane-color={lanes[seat.lane]?.color}>
              <span class="lane">{laneName(lanes, seat.lane, laneNumber)}</span>
              {name(seat.driver)}
            </li>
          {/each}
        </ul>
      </li>
    {/each}
  </ol>

  {#if meeting.standings.length > 0}
    <h2>{t('meeting.standings')}</h2>
    {@render table(meeting.standings)}
    {#each rounds as round (round.round)}
      <h2>{t(`meeting.round.${round.round}`)}</h2>
      {@render table(round.standings)}
    {/each}
  {/if}
</section>

<style>
  .meeting {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  h2 {
    margin: 8px 0 0;
    font-size: 15px;
    color: var(--muted);
  }

  .heats {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }

  .heat {
    min-width: 180px;
    padding: 10px 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 2px solid var(--border);
  }

  .heat-driven {
    color: var(--muted);
  }

  .heat-driving,
  .heat-next {
    border-color: var(--accent);
  }

  .heat-title {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-weight: 700;
    margin-bottom: 6px;
  }

  .heat ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .heat ul li {
    padding-left: 8px;
    border-left: 6px solid var(--lane-color);
  }

  .lane {
    color: var(--muted);
    margin-right: 6px;
  }

  .badge {
    font-size: 13px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .heat-driven .badge {
    background: var(--bg);
    color: var(--muted);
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
    padding: 4px 10px;
  }

  td {
    padding: 6px 10px;
    border-top: 1px solid var(--border);
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .position {
    font-weight: 800;
  }

  .hint {
    margin: 0;
    color: var(--muted);
  }
</style>
