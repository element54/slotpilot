<script lang="ts">
  // A race in heats for race control: the heat plan with the heat under
  // way or next, whose drivers show the fuel and tires they start with,
  // the tires coloured by the run's rules as in the race views.
  import FuelBar from './FuelBar.svelte';
  import TireBar from './TireBar.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { entrantName, entrantOf, heatStatus, heatTitle } from './lib/meeting';
  import type { Lane, Meeting, RaceStatus, TireRules } from './lib/protocol';

  let {
    meeting,
    state,
    lanes,
    tires,
    t,
  }: {
    meeting: Meeting;
    state: RaceStatus;
    lanes: Lane[];
    /** The run's tire rules (`Snapshot.tires`): the bar turns low from the
     * highest reminder on. */
    tires: TireRules | null | undefined;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  const title = (index: number) => {
    const { key, params } = heatTitle(meeting.heats, index);
    return t(key, params);
  };
</script>

<section class="plan">
  <h2 class="section-head">{t('meeting.plan')}</h2>
  {#if meeting.heats.length === 0}
    <p class="muted">{t('meeting.no_entrants')}</p>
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
              <span class="lane">{laneName(lanes, seat.lane, t)}</span>
              {name(seat.driver)}
              {#if seat.fuel}<FuelBar fuel={seat.fuel} {t} label />{/if}
              {#if seat.tires}<TireBar tires={seat.tires} rules={tires} {t} label />{/if}
            </li>
          {/each}
        </ul>
      </li>
    {/each}
  </ol>
</section>

<style>
  .plan {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
    font-size: var(--text-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--running-bg);
    color: var(--running-fg);
  }

  .heat-driven .badge {
    background: var(--bg);
    color: var(--muted);
  }
</style>
