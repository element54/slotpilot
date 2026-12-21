<script lang="ts">
  // Race control's standings of the run on the race page: a row per lane
  // with its driver, team and car, laps, times, the gap or spread with
  // penalties and pit stops, and the tanks and tires; a team car is handed
  // to another driver here.

  import { lapsWithMetreLap } from './lib/metreLaps';
  import FuelBar from './FuelBar.svelte';
  import PickBox from './PickBox.svelte';
  import TireBar from './TireBar.svelte';
  import { tireWeather } from './lib/tires';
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
  import { gapLabel } from './lib/session';
  import { laneCountdown } from './lib/startLights';
  import { changeBadge } from './lib/teams';
  import { offMeanText, spreadText } from './lib/views/standings';

  interface Props {
    snapshot: Snapshot;
    role: Role | null;
    /** The start lights count down: setup is closed, a pause calls it off. */
    countingDown: boolean;
    /** What the standings call a lane: its driver, else the lane's name. */
    lane: (index: number) => string;
    connection: Connection;
    t: (key: MessageKey, params?: Params) => string;
  }

  let { snapshot, role, countingDown, lane, connection, t }: Props = $props();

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
</script>

<div class="standings">
  <table>
    <thead>
      <tr>
        <th>{t('column.position')}</th>
        <th>{t('column.lane')}</th>
        <th class="number">{t('column.laps')}</th>
        <th class="number">{t('column.last')}</th>
        <th class="number">{t('column.best')}</th>
        <th class="number">
          {t(
            snapshot.standings.some((standing) => standing.consistency)
              ? 'column.spread'
              : 'column.gap',
          )}
        </th>
        {#if withFuel}<th class="fuel">{t('column.fuel')}</th>{/if}
        {#if withTires}<th class="fuel">{t('tires.label')}</th>{/if}
      </tr>
    </thead>
    <tbody>
      {#each snapshot.standings as standing, index (standing.lane)}
        {@const entry = snapshot.track.lanes[standing.lane]}
        {@const countdown = laneCountdown(snapshot, standing.lane)}
        {@const mark = raceMark({
          ...standing,
          finished: standing.finished && !standing.disqualified,
        })}
        <tr
          style:--lane-color={entry?.color}
          class:disqualified={standing.disqualified || mark === 'out'}
        >
          <td class="position">{index + 1}</td>
          <td class="lane">
            <div class="who">
              {#if entry?.driver?.photo}
                <img class="avatar" src={entry.driver.photo} alt="" />
              {:else if entry?.driver}
                <span class="avatar">{entry.driver.short_name}</span>
              {/if}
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
                {#if entry?.team}<div class="team">{entry.team.name}</div>{/if}
                {#if entry?.car}<div class="car">{entry.car.name}</div>{/if}
                {#if countdown}
                  <div class="lane-start"><LaneStartMark start={countdown} {t} /></div>
                {/if}
                {#if entry?.team && changingDrivers}
                  <label class="at-controller">
                    <span>{t('race.at_controller')}</span>
                    <PickBox
                      value={entry.driver ? String(entry.driver.id) : ''}
                      entries={idEntries(entry.drivers ?? [])}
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
          <td class="number laps">{lapsWithMetreLap(standing.laps, standing.metre_lap)}</td>
          <td class="number">{formatLapTime(standing.last_lap_ms)}</td>
          <td class="number">{formatLapTime(standing.best_lap_ms)}</td>
          <td class="number">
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
              {gapLabel(standing.gap, t)}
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
          {#if withFuel}
            <td class="fuel">
              {#if standing.fuel}<FuelBar fuel={standing.fuel} {t} />{/if}
            </td>
          {/if}
          {#if withTires}
            <td class="fuel">
              {#if standing.tires}
                <TireBar
                  tires={standing.tires}
                  rules={snapshot.tires}
                  weather={tireWeather(snapshot)}
                  {t}
                />
              {/if}
            </td>
          {/if}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .who {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .avatar {
    width: 48px;
    height: 48px;
    flex: none;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-size: var(--text-md);
    font-weight: 700;
    background: var(--bg);
    border: 1px solid var(--border);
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

  /* Room for the bars: 8em of the table's large type, so that with fuel
     and tires all columns fit main's full width. */
  td.fuel,
  th.fuel {
    min-width: 8em;
  }

  /* Narrower than main's full width (a smaller window, the side menu open):
     tighter cells, so every column still fits at 1280 pixels. */
  @container (width < 1060px) {
    th {
      padding: 0 10px;
    }

    td {
      padding: 16px 10px;
    }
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
    margin-left: 12px;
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
</style>
