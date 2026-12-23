<script lang="ts">
  // A race in heats for race control: the heat plan with the heat under
  // way or next, whose drivers show the fuel and tires they start with,
  // the tires coloured by the run's rules as in the race views. In setup
  // (`setup`) it is a box of its own, below a tournament bracket folded, and
  // the first heat's drivers show whether they are ready, with race
  // control's button to say so.
  import FuelBar from './FuelBar.svelte';
  import ReadyCount from './ReadyCount.svelte';
  import ReadyToggle from './ReadyToggle.svelte';
  import TireBar from './TireBar.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { laneName } from './lib/lanes';
  import { entrantName, entrantOf, heatStatus, heatTitle, nextHeat } from './lib/meeting';
  import { setupFuel } from './lib/laneRows';
  import type {
    ClientMessage,
    Lane,
    Meeting,
    RaceStatus,
    Snapshot,
    TireRules,
  } from './lib/protocol';
  import { readyState } from './lib/ready';

  let {
    meeting,
    state,
    lanes,
    tires,
    setup = null,
    t,
  }: {
    meeting: Meeting;
    state: RaceStatus;
    lanes: Lane[];
    /** The run's tire rules (`Snapshot.tires`): the bar turns low from the
     * highest reminder on. */
    tires: TireRules | null | undefined;
    /** Shown in race control's setup, before the first heat. */
    setup?: {
      snapshot: Pick<Snapshot, 'ready' | 'standings'>;
      /** Race control may mark lanes ready or not ready. */
      canMark: boolean;
      send: (message: ClientMessage) => void;
    } | null;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const next = $derived(nextHeat(meeting, state));
  const ready = $derived(setup?.snapshot.ready);
  /** Folded below a bracket, which shows the same heats; open while it
   * tells who is ready. */
  const folded = $derived(setup !== null && Boolean(meeting.bracket));

  /** Where a heat stands; the first one is next already in setup. */
  const statusOf = (index: number) =>
    setup !== null && index === next ? 'next' : heatStatus(meeting, index, state);

  const name = (driver: number) => {
    const entrant = entrantOf(meeting, driver);
    return entrant ? entrantName(entrant) : '–';
  };
  const title = (index: number) => {
    const { key, params } = heatTitle(meeting.heats, index);
    return t(key, params);
  };
</script>

{#snippet heats()}
  <ol class="heats">
    {#each meeting.heats as heat, index (index)}
      {@const status = statusOf(index)}
      <li class="heat heat-{status}">
        <div class="heat-title">
          <span>{title(index)}</span>
          {#if status !== 'planned'}
            <span class="badge">{t(`meeting.status.${status}`)}</span>
          {/if}
        </div>
        <ul>
          {#each heat.seats as seat (seat.lane)}
            {@const asked = setup && index === next ? readyState(ready, seat.lane) : null}
            {@const fuel =
              seat.fuel ?? (setup && index === next ? setupFuel(setup.snapshot, seat.lane) : null)}
            <li style:--lane-color={lanes[seat.lane]?.color}>
              <div class="seat">
                <span>
                  <span class="lane">{laneName(lanes, seat.lane, t)}</span>
                  {name(seat.driver)}
                </span>
                {#if setup && asked !== null}
                  <ReadyToggle
                    lane={seat.lane}
                    name={laneName(lanes, seat.lane, t)}
                    ready={asked === 'ready'}
                    canMark={setup.canMark}
                    compact
                    send={setup.send}
                    {t}
                  />
                {/if}
              </div>
              {#if fuel}<FuelBar {fuel} {t} label />{/if}
              {#if seat.tires}<TireBar tires={seat.tires} rules={tires} {t} label />{/if}
            </li>
          {/each}
        </ul>
      </li>
    {/each}
  </ol>
{/snippet}

{#if setup}
  <section class="panel wide in-setup">
    {#if folded}
      <details class="fold" open={(ready?.lanes.length ?? 0) > 0}>
        <summary>
          <h2>{t('meeting.plan')}</h2>
          <span class="muted">{t('meeting.plan_count', { count: meeting.heats.length })}</span>
        </summary>
        <ReadyCount {ready} {t} />
        {@render heats()}
      </details>
    {:else}
      <div class="panel-head">
        <h2>{t('meeting.plan')}</h2>
        <ReadyCount {ready} {t} />
      </div>
      {@render heats()}
    {/if}
  </section>
{:else}
  <section class="plan">
    <h2 class="section-head">{t('meeting.plan')}</h2>
    {#if meeting.heats.length === 0}
      <p class="muted">{t('meeting.no_entrants')}</p>
    {/if}
    {@render heats()}
  </section>
{/if}

<style>
  .plan {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .in-setup .heats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 250px), 1fr));
  }

  summary h2 {
    font-size: var(--text-xl);
  }

  details .heats {
    margin-top: 8px;
  }

  .seat {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .seat :global(.state-badge) {
    padding: 3px 8px;
    font-size: var(--text-sm);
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
