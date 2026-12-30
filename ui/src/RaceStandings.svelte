<script lang="ts">
  // Race control's standings of the run on the race page: a row per lane
  // with its driver, team and car, laps, times, the gap or spread with
  // penalties and pit stops, and the tanks and tires; a team car is handed
  // to another driver here, and buttons open the form for a penalty or a
  // correction of the row's driver (RaceRun.svelte).

  import { shownTeam, withPickNames } from './lib/driverNames';
  import { tick } from 'svelte';
  import LapsCount from './LapsCount.svelte';
  import { runMetreLapDigits } from './lib/metreLaps';
  import Avatar from './Avatar.svelte';
  import FuelBar from './FuelBar.svelte';
  import PickBox from './PickBox.svelte';
  import TireBar from './TireBar.svelte';
  import { tireWeather } from './lib/tires';
  import Gavel from '@lucide/svelte/icons/gavel';
  import PencilLine from '@lucide/svelte/icons/pencil-line';
  import LaneStartMark from './views/LaneStartMark.svelte';
  import type { Role } from './lib/api';
  import type { Connection } from './lib/connection.svelte';
  import { formatLapTime } from './lib/format';
  import type { MessageKey, Params } from './lib/i18n';
  import { raceMark } from './lib/knockout';
  import { penaltyBadges } from './lib/penalties';
  import { can } from './lib/permissions';
  import { idEntries } from './lib/pick';
  import { pitBadge } from './lib/pits';
  import { usesFuel, type Snapshot } from './lib/protocol';
  import type { RaceForm, RaceFormKind } from './lib/raceForm';
  import { gapLabel } from './lib/session';
  import { laneCountdown } from './lib/startLights';
  import { changeBadge } from './lib/teams';
  import { offMeanText, rowsOf, spreadText } from './lib/views/standings';

  interface Props {
    snapshot: Snapshot;
    role: Role | null;
    /** The start lights count down: setup is closed, a pause calls it off. */
    countingDown: boolean;
    /** What the standings call a lane: its driver, else the lane's name. */
    lane: (index: number) => string;
    connection: Connection;
    /** What race control may give in this run, at a driver's row. */
    may: { penalties: boolean; corrections: boolean };
    /** Whether it may right now; the buttons keep their room if not. */
    giving: boolean;
    /** The form open, whose row stands out. */
    form: RaceForm | null;
    /** `button` was pressed to open (or close) the form for row `lane`. */
    onopen: (kind: RaceFormKind, lane: number, button: HTMLElement) => void;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { snapshot, role, countingDown, lane, connection, may, giving, form, onopen, t }: Props =
    $props();

  /** Whether race control may hand a team car to another driver now. */
  const changingDrivers = $derived(
    can(role, 'control_race') &&
      !countingDown &&
      (snapshot?.state === 'running' || snapshot?.state === 'paused'),
  );
  /** Whether the standings show tanks: in a race or practice whose profile uses fuel. */
  const withFuel = $derived(snapshot != null && usesFuel(snapshot.kind) && snapshot.fuel);
  /** Whether the standings show tires: as tanks, with tire wear. */
  const withTires = $derived(
    snapshot != null && usesFuel(snapshot.kind) && snapshot.tires !== undefined,
  );
  /** Both share a column. */
  const withBars = $derived(withFuel || withTires);
  const withActions = $derived(may.penalties || may.corrections);
  const metreDigits = $derived(runMetreLapDigits(snapshot));
  const consistent = $derived(snapshot.standings.some((standing) => standing.consistency));
  const gapTitle = $derived(t(consistent ? 'column.spread' : 'column.gap'));

  /** Each lane's place, among everyone who drove where they take turns. */
  const places = $derived(new Map(rowsOf(snapshot, null).map((row) => [row.lane, row.position])));

  let table: HTMLTableElement;
  const order = $derived(snapshot.standings.map((standing) => standing.lane).join());
  // A row that changes its place loses the focus in the browser: it gets it
  // back, or the next press of the space bar would pause the race.
  $effect.pre(() => {
    void order;
    const focused = document.activeElement as HTMLElement | null;
    if (!table?.contains(focused)) return;
    void tick().then(() => {
      if (focused?.isConnected && document.activeElement === document.body) {
        focused.focus({ preventScroll: true });
      }
    });
  });

  /** The room for the standings, once known. */
  let width = $state(0);
  /** Below it the type is smaller: with the buttons beside a tank or tires
   * every column needs more room. A class rather than a container query, as
   * it goes by the columns too. */
  const compactBelow = $derived(withBars && withActions ? 1200 : 860);
  const compact = $derived(width > 0 && width < compactBelow);
</script>

{#snippet action(kind: RaceFormKind, row: number)}
  {@const Icon = kind === 'penalty' ? Gavel : PencilLine}
  {@const label = t(kind === 'penalty' ? 'race.penalty_for' : 'race.correction_for', {
    name: lane(row),
  })}
  <button
    type="button"
    class="small"
    title={label}
    aria-label={label}
    aria-expanded={form?.kind === kind && form.lane === row}
    onclick={(event) => onopen(kind, row, event.currentTarget)}
  >
    <Icon /><span class="text">{t(kind === 'penalty' ? 'race.penalty' : 'race.correction')}</span>
  </button>
{/snippet}

<div
  class="standings"
  class:compact
  class:with-bars={withBars}
  class:with-tires={withTires}
  bind:clientWidth={width}
>
  <table bind:this={table}>
    <thead>
      <tr>
        <th>{t('column.position')}</th>
        <th>{t('column.lane')}</th>
        <th class="number">{t('column.laps')}</th>
        <th class="number">{t('column.last')}</th>
        <th class="number">{t('column.best')}</th>
        <th class="number">{gapTitle}</th>
        {#if withBars}
          <th class="fuel">
            {t(
              withFuel && withTires
                ? 'column.fuel_tires'
                : withFuel
                  ? 'column.fuel'
                  : 'tires.label',
            )}
          </th>
        {/if}
        {#if withActions}
          <th><span class="visually-hidden">{t('race.entries')}</span></th>
        {/if}
      </tr>
    </thead>
    <tbody>
      {#each snapshot.standings as standing (standing.lane)}
        {@const entry = snapshot.track.lanes[standing.lane]}
        {@const countdown = laneCountdown(snapshot, standing.lane)}
        {@const mark = raceMark({
          ...standing,
          finished: standing.finished && !standing.disqualified,
        })}
        <tr
          style:--lane-color={entry?.color}
          class:disqualified={standing.disqualified || mark === 'out'}
          class:open={form?.lane === standing.lane}
        >
          <td class="position">{places.get(standing.lane)}</td>
          <td class="lane">
            <div class="who">
              {#if entry?.driver}<Avatar driver={entry.driver} />{/if}
              <div>
                {lane(standing.lane)}
                {#if mark}<span
                    class="finished"
                    class:danger={mark === 'danger'}
                    class:out={mark === 'out'}
                  >
                    {t(
                      mark === 'danger'
                        ? 'knockout.danger'
                        : mark === 'out'
                          ? 'knockout.out'
                          : 'standing.finished',
                    )}
                  </span>{/if}
                {#if entry?.team}<div class="team">{shownTeam(entry.team, entry.drivers)}</div>{/if}
                {#if entry?.car}<div class="car">{entry.car.name}</div>{/if}
                {#if countdown}
                  <div class="lane-start"><LaneStartMark start={countdown} {t} /></div>
                {/if}
                {#if entry?.team && changingDrivers}
                  <label class="at-controller">
                    <span>{t('race.at_controller')}</span>
                    <PickBox
                      value={entry.driver ? String(entry.driver.id) : ''}
                      entries={idEntries(withPickNames(entry.drivers ?? []))}
                      label={`${lane(standing.lane)}: ${t('race.at_controller')}`}
                      onchange={(value) =>
                        connection.send({
                          type: 'change_driver',
                          lane: standing.lane,
                          driver: Number(value),
                        })}
                      {t}
                    />
                  </label>
                {/if}
              </div>
            </div>
          </td>
          <td class="number laps" data-label={t('column.laps')}>
            <LapsCount
              laps={standing.laps}
              metreLap={standing.metre_lap}
              digits={metreDigits}
              {t}
            />
          </td>
          <td class="number last" data-label={t('column.last')}>
            {formatLapTime(standing.last_lap_ms)}
          </td>
          <td class="number best" data-label={t('column.best')}>
            {formatLapTime(standing.best_lap_ms)}
          </td>
          <td class="number gap" data-label={gapTitle}>
            {#if standing.consistency}
              {spreadText(standing.consistency)}
              {#if standing.consistency.last_off_mean_ms !== null}
                <div class="muted">
                  {t('view.last_off_mean', {
                    time: offMeanText(standing.consistency.last_off_mean_ms),
                  })}
                </div>
              {/if}
            {:else}
              <span class="figure">{gapLabel(standing.gap, t)}</span>
            {/if}
            {#if standing.penalty_ms > 0}
              <div class="penalty">
                {t('standing.penalty', { time: formatLapTime(standing.penalty_ms) })}
              </div>
            {/if}
            {#each penaltyBadges(standing, t) as badge (badge)}
              <div class="penalty">{badge}</div>
            {/each}
            {#if pitBadge(standing, t)}
              <div class="pits">{pitBadge(standing, t)}</div>
            {/if}
            {#if changeBadge(standing, t)}
              <div class="pits">{changeBadge(standing, t)}</div>
            {/if}
            {#if snapshot.power_cut?.includes(standing.lane)}
              <div class="penalty">{t('race.power_cut')}</div>
            {/if}
          </td>
          {#if withBars}
            <td class="fuel">
              {#if withFuel && standing.fuel}<FuelBar fuel={standing.fuel} {t} />{/if}
              {#if withTires && standing.tires}
                <TireBar
                  tires={standing.tires}
                  rules={snapshot.tires}
                  weather={tireWeather(snapshot)}
                  {t}
                />
              {/if}
            </td>
          {/if}
          {#if withActions}
            <td class="act">
              <div class:idle={!giving}>
                {#if may.penalties}{@render action('penalty', standing.lane)}{/if}
                {#if may.corrections}{@render action('correction', standing.lane)}{/if}
              </div>
            </td>
          {/if}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .who {
    --avatar-size: 48px;
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .car,
  .team {
    font-size: var(--text-base);
    color: var(--muted);
  }

  .at-controller {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-md);
    margin-top: 4px;
  }

  .at-controller :global(.combo) {
    width: 160px;
  }

  /* The standings never reach past main, under the sticky command bar or
     beyond the page: when the window is too narrow for every column even
     with the tighter cells below (a phone), they scroll sideways on their
     own. A container, so the cells can tighten by the room main gives
     them (which the side menu narrows), not by the window. */
  .standings {
    position: relative;
    overflow-x: auto;
    container-type: inline-size;
  }

  table {
    width: 100%;
    border-collapse: separate;
    border-spacing: 0 8px;
    font-size: var(--text-3xl);
  }

  th {
    text-align: left;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 600;
    padding: 0 16px;
  }

  td {
    background: var(--surface);
    padding: 16px;
  }

  td:first-child {
    border-left: 10px solid var(--lane-color);
    border-radius: 12px 0 0 12px;
  }

  td:last-child {
    border-radius: 0 12px 12px 0;
  }

  tr.disqualified td {
    color: var(--muted);
  }

  .penalty {
    color: var(--highlight);
    font-size: 0.8em;
  }

  .pits {
    color: var(--muted);
    font-size: 0.8em;
  }

  /* Room for the bars. */
  td.fuel,
  th.fuel {
    min-width: 6.5em;
  }

  /* The name takes the room left, the notes below a gap wrap. A very long
     word of it breaks before it would push the buttons out of sight. */
  td.lane {
    width: 100%;
    min-width: 9em;
    overflow-wrap: anywhere;
  }

  td.gap {
    min-width: 6.5em;
  }

  .figure {
    white-space: nowrap;
  }

  .act > div {
    display: flex;
    justify-content: end;
    gap: 6px;
  }

  /* While the start lights count down nothing is given, and nothing moves. */
  .act > .idle {
    visibility: hidden;
  }

  .act button {
    padding: 8px 12px;
    font-size: var(--text-base);
    /* Clear of the sticky command bar when the focus comes back. */
    scroll-margin-block: var(--below-controls, 190px) 12px;
  }

  .act button[aria-expanded='true'] {
    border-color: var(--accent);
    color: var(--accent);
  }

  /* The row whose form is open. */
  tr.open td {
    background: var(--row-hover);
    border-block: 2px solid var(--accent);
    padding-block: 14px;
  }

  tr.open td:last-child {
    border-right: 2px solid var(--accent);
  }

  .number {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .position,
  .laps {
    font-weight: 800;
  }

  .finished {
    display: inline-block;
    margin-left: 12px;
    white-space: nowrap;
    font-size: var(--text-base);
    color: var(--running-fg);
    background: var(--running-bg);
    padding: 4px 10px;
    border-radius: 999px;
  }

  /* In a knock-out race: in danger of going out next, or out; the colours
     of the race views' marks. */
  .finished.danger {
    color: var(--button-danger-fg);
    background: var(--button-danger);
  }

  .finished.out {
    color: var(--bg);
    background: var(--muted);
  }

  /* In a pursuit race, the lane's countdown to its own green: the start
     mark of the race views (LaneStartMark.svelte), at the size of the
     lines below the name. */
  .lane-start {
    --finish-size: var(--text-base);
    max-width: 14em;
    margin-top: 6px;
  }

  /* Narrower than main's full width (a smaller window, the side menu open,
     something beside it): tighter cells, with a tank and tires earlier. */
  @container (width < 1060px) {
    th {
      padding: 0 10px;
    }

    td {
      padding: 16px 10px;
    }
  }

  @container (width < 1300px) {
    .with-bars:not(.compact) th {
      padding-inline: 10px;
    }

    .with-bars:not(.compact) td {
      padding-inline: 10px;
    }
  }

  /* The buttons show only their icon, with a tank and tires earlier. */
  @container (width < 1300px) {
    .with-bars .text {
      display: none;
    }

    .with-bars .act button {
      padding: 8px 10px;
    }

    .with-bars .act :global(svg) {
      margin: 0;
    }
  }

  @container (width < 1000px) {
    .text {
      display: none;
    }

    .act button {
      padding: 8px 10px;
    }

    .act :global(svg) {
      margin: 0;
    }
  }

  /* Where not every column fits (`compactBelow`): smaller type and no
     photos. As light as the plain rules, so that the rows of a phone below
     still win. */
  :where(.compact) table {
    font-size: var(--text-xl);
  }

  :where(.compact) th,
  :where(.compact) td {
    padding-inline: 5px;
  }

  :where(.compact) td.gap {
    min-width: 5.5em;
  }

  :where(.compact) td.fuel,
  :where(.compact) th.fuel {
    --fuel-bar-min: 2em;
    min-width: 5.5em;
  }

  :where(.compact) td.lane {
    min-width: 7em;
  }

  /* The word beside a bar ("empty", "worn out") goes below it where the
     column is too narrow for both. */
  .compact td.fuel > :global(:has(> .note)) {
    flex-wrap: wrap;
    justify-content: end;
  }

  :where(.compact.with-tires) td.fuel {
    min-width: 7em;
  }

  :where(.compact) .at-controller {
    flex-direction: column;
    align-items: start;
  }

  /* Two bars make a row high enough for a button above the other. */
  :where(.compact).with-tires .act > div {
    flex-direction: column;
    align-items: end;
  }

  :where(.compact) th {
    font-size: var(--text-md);
  }

  :where(.compact) td {
    padding-block: 12px;
  }

  :where(.compact) tr.open td {
    padding-block: 10px;
  }

  :where(.compact) .car,
  :where(.compact) .team {
    font-size: var(--text-md);
  }

  :where(.compact) .who {
    --avatar-size: 0px;
    gap: 0;
  }

  :where(.compact) .who > :global(.avatar) {
    display: none;
  }

  :where(.compact) .finished {
    margin-left: 0;
    padding: 2px 8px;
    font-size: var(--text-sm);
  }

  /* A phone or a narrow tablet: each row on several lines, the figures with
     their names above them. */
  @container (width < 690px) {
    table,
    tbody {
      display: block;
    }

    thead {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }

    tbody tr {
      display: grid;
      grid-template-columns: repeat(12, minmax(0, 1fr));
      align-items: center;
      margin-top: 8px;
      padding: 10px;
      gap: 8px 6px;
      border-left: 10px solid var(--lane-color);
      border-radius: 12px;
      background: var(--surface);
    }

    tbody tr.open {
      background: var(--row-hover);
      outline: 2px solid var(--accent);
      outline-offset: -2px;
    }

    tbody tr > td,
    tbody tr.open > td,
    tbody tr > td:first-child,
    tbody tr.open > td:last-child {
      min-width: 0;
      padding: 0;
      border: none;
      border-radius: 0;
      background: none;
    }

    td.position {
      grid-column: span 1;
    }

    td.lane {
      width: auto;
      grid-column: 2 / -1;
      overflow-wrap: anywhere;
    }

    tr:has(> .act) > td.lane {
      grid-column: 2 / span 7;
    }

    .with-tires .act > div {
      flex-direction: row;
    }

    td.act {
      grid-area: 1 / 9 / auto / -1;
    }

    td.laps {
      grid-column: 1 / span 2;
    }

    td.last,
    td.best {
      grid-column: span 3;
    }

    td.gap {
      min-width: 0;
      grid-column: span 4;
    }

    td.fuel {
      --fuel-bar-min: 3em;
      min-width: 0;
      grid-column: 1 / -1;
    }

    td.number {
      align-self: start;
    }

    td.number::before {
      content: attr(data-label);
      display: block;
      font-size: var(--text-sm);
      font-weight: 600;
      color: var(--muted);
    }
  }
</style>
