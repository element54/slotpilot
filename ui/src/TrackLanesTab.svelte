<script lang="ts">
  // The lanes tab of the track profile editor: a table of the lanes'
  // settings, one of their wiring and one of their further sensors.

  import type { Snippet } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import { pinHint } from './lib/wiring';
  import type { MessageKey, Params } from './lib/i18n';
  import {
    MAX_LANES,
    REFUEL_KINDS,
    MAX_TIMING_POINTS,
    SPEED_TRAP_KINDS,
    addTimingPoint,
    laneRows,
    removeTimingPoint,
    addLane,
    removeLane,
    hasWiredDevice,
    type LaneForm,
    type PinForm,
    type SeenDevicePins,
    type TrackForm,
  } from './lib/profiles';
  import IconButton from './IconButton.svelte';
  import DeleteButton from './DeleteButton.svelte';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';

  interface Props {
    t: (key: MessageKey, params?: Params) => string;
    /** The track profile's form. */
    track: TrackForm;
    /** The pins last seen of each device, with when. */
    seen: SeenDevicePins;
    /** What the pin fields hold: with several devices "device · pin". */
    pinHeading: string;
    /** The field of a pin as "device · pin", as the editor has it. */
    devicePin: Snippet<[form: PinForm, label: string, use: 'input' | 'output']>;
  }

  let { t, track = $bindable(), seen, pinHeading, devicePin }: Props = $props();

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }
</script>

<!-- One input or output of a lane: its number (empty: not wired) and the
     level at which it is active or on. -->
{#snippet pinCell(form: PinForm, label: string, level: MessageKey)}
  <!-- A pin of a lane in one cell: number and level side by side. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  {@const hint = pinHint(seen[form.device]?.pins ?? [], form.number, use)}
  <div class="pin-cell">
    {@render devicePin(form, label, use)}
    <select bind:value={form.level} aria-label={`${label}: ${t(level)}`}>
      <option value="low">{t('profiles.level.low')}</option>
      <option value="high">{t('profiles.level.high')}</option>
    </select>
  </div>
  {#if hint !== null}
    <small class="pin-hint" class:missing={'missing' in hint}>
      {'label' in hint ? hint.label : t('profiles.pin_missing')}
    </small>
  {/if}
{/snippet}

{#snippet pinHead(label: string, level: MessageKey)}
  <th scope="col">
    {label}
    <small>{pinHeading} · {t(level)}</small>
  </th>
{/snippet}

{#snippet notUsed()}
  <td class="not-used">–</td>
{/snippet}

{#snippet laneHead(lane: LaneForm, index: number)}
  <!-- The lane a row is about; stays in view when the table scrolls. -->
  <th scope="row">
    <span class="lane-head">
      <span class="lane-square" style:--lane-color={lane.color}></span>
      {t('profiles.lane', { number: index + 1 })}
    </span>
  </th>
{/snippet}

{#snippet lanePin(form: PinForm | undefined, index: number, name: string)}
  <!-- An input of a lane; a dash where the lane does not use it. -->
  {#if form}
    <td class="pin">
      {@render pinCell(
        form,
        `${t('profiles.lane', { number: index + 1 })}, ${name}`,
        'profiles.level.active',
      )}
    </td>
  {:else}
    {@render notUsed()}
  {/if}
{/snippet}

{#snippet laneSettings(rows: ReturnType<typeof laneRows>)}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          <th scope="col">{t('profiles.lane_name')}</th>
          <th scope="col">{t('profiles.lane_color')}</th>
          <th scope="col">{t('profiles.min_lap_s')}</th>
          <th scope="col">{t('profiles.length_cm')}</th>
          <th scope="col">{t('profiles.refuel')}</th>
          <th scope="col">
            {t('profiles.timing_points_row')}<HelpTip
              {t}
              topic={t('profiles.timing_points_row')}
              text={t('profiles.timing_hint')}
            />
          </th>
          <th scope="col">{t('profiles.speed_trap')}</th>
          {#if rows.trapSensors}<th scope="col">{t('profiles.trap_distance_cm')}</th>{/if}
          {#if rows.trapSector}
            <th scope="col">{t('profiles.trap_sector')}</th>
            <th scope="col">{t('profiles.trap_length_cm')}</th>
          {/if}
          <th scope="col"><span class="visually-hidden">{t('profiles.remove_lane')}</span></th>
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            <td class="name">
              <input
                bind:value={lane.name}
                aria-label={`${label}: ${t('profiles.lane_name')}`}
                placeholder={t('profiles.lane_name_hint', { number: index + 1 })}
                autocomplete="off"
              />
            </td>
            <td>
              <input
                type="color"
                bind:value={lane.color}
                aria-label={`${label}: ${t('profiles.lane_color')}`}
              />
            </td>
            <td>
              <input
                type="number"
                min="0.001"
                step="any"
                aria-label={`${label}: ${t('profiles.min_lap_s')}`}
                value={lane.minLapS ?? ''}
                oninput={(e) => (lane.minLapS = numberOf(e.currentTarget))}
              />
            </td>
            <td>
              <input
                type="number"
                min="1"
                step="1"
                placeholder={t('profiles.length_cm_hint')}
                aria-label={`${label}: ${t('profiles.length_cm')}`}
                value={lane.lengthCm ?? ''}
                oninput={(e) => (lane.lengthCm = numberOf(e.currentTarget))}
              />
            </td>
            <td class="choice">
              <select bind:value={lane.refuel} aria-label={`${label}: ${t('profiles.refuel')}`}>
                {#each REFUEL_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.refuel.${kind}`)}</option>
                {/each}
              </select>
            </td>
            <td>
              <span class="stepper">
                <IconButton
                  icon={Minus}
                  label={t('profiles.remove_timing_point')}
                  disabled={lane.timingPoints.length === 0}
                  onclick={() =>
                    (track = removeTimingPoint(track, index, lane.timingPoints.length - 1))}
                />
                <span class="count">{lane.timingPoints.length}</span>
                <IconButton
                  icon={Plus}
                  label={t('profiles.add_timing_point')}
                  disabled={lane.timingPoints.length >= MAX_TIMING_POINTS}
                  onclick={() => (track = addTimingPoint(track, index))}
                />
              </span>
            </td>
            <td class="choice">
              <select bind:value={lane.trap} aria-label={`${label}: ${t('profiles.speed_trap')}`}>
                {#each SPEED_TRAP_KINDS as kind (kind)}
                  <option value={kind}>{t(`profiles.speed_trap.${kind}`)}</option>
                {/each}
              </select>
            </td>
            {#if rows.trapSensors}
              {#if lane.trap === 'sensors'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_distance_cm')}`}
                    value={lane.trapDistanceCm ?? ''}
                    oninput={(e) => (lane.trapDistanceCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/if}
            {#if rows.trapSector}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    max={lane.timingPoints.length + 1}
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_sector')}`}
                    value={lane.trapSector ?? ''}
                    oninput={(e) => (lane.trapSector = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
              {#if lane.trap === 'sector'}
                <td>
                  <input
                    type="number"
                    min="1"
                    step="1"
                    aria-label={`${label}: ${t('profiles.trap_length_cm')}`}
                    value={lane.trapLengthCm ?? ''}
                    oninput={(e) => (lane.trapLengthCm = numberOf(e.currentTarget))}
                  />
                </td>
              {:else}
                {@render notUsed()}
              {/if}
            {/if}
            <td>
              <div class="row-actions">
                <DeleteButton
                  label={`${label}: ${t('profiles.remove_lane')}`}
                  disabled={track.lanes.length <= 1}
                  onclick={() => (track = removeLane(track, index))}
                />
              </div>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneWiring()}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          {@render pinHead(t('profiles.sensor'), 'profiles.level.active')}
          {@render pinHead(t('profiles.power'), 'profiles.level.on')}
          {@render pinHead(t('profiles.chaos'), 'profiles.level.active')}
          <th scope="col">
            {t('profiles.chaos_kind')}<HelpTip
              {t}
              topic={t('profiles.chaos_kind')}
              text={t('profiles.chaos_kind_hint')}
            />
          </th>
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            {@render lanePin(lane.sensor, index, t('profiles.sensor'))}
            <td class="pin">
              {@render pinCell(lane.power, `${label}, ${t('profiles.power')}`, 'profiles.level.on')}
            </td>
            {@render lanePin(lane.chaos, index, t('profiles.chaos'))}
            <td class="chaos-kind">
              <select
                value={lane.chaos.switch ? 'switch' : 'button'}
                onchange={(e) => (lane.chaos.switch = e.currentTarget.value === 'switch')}
                aria-label={`${label}, ${t('profiles.chaos')}: ${t('profiles.chaos_kind')}`}
              >
                <option value="button">{t('profiles.chaos_kind.button')}</option>
                <option value="switch">{t('profiles.chaos_kind.switch')}</option>
              </select>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneMoreSensors(rows: ReturnType<typeof laneRows>)}
  <div class="table-frame">
    <table class="lane-table">
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          {#if rows.refuelSensor}
            {@render pinHead(t('profiles.refuel_sensor'), 'profiles.level.active')}
          {/if}
          {#if rows.refuelZone}
            {@render pinHead(t('profiles.refuel_entry'), 'profiles.level.active')}
            {@render pinHead(t('profiles.refuel_exit'), 'profiles.level.active')}
          {/if}
          {#each { length: rows.timingPoints }, p (p)}
            {@render pinHead(
              t('profiles.timing_point', { number: p + 1 }),
              'profiles.level.active',
            )}
          {/each}
          {#if rows.trapSensors}
            {@render pinHead(t('profiles.trap_entry'), 'profiles.level.active')}
            {@render pinHead(t('profiles.trap_exit'), 'profiles.level.active')}
          {/if}
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const zone = lane.refuel === 'zone'}
          {@const trap = lane.trap === 'sensors'}
          <tr>
            {@render laneHead(lane, index)}
            {#if rows.refuelSensor}
              {@render lanePin(
                lane.refuel === 'sensor' ? lane.refuelSensor : undefined,
                index,
                t('profiles.refuel_sensor'),
              )}
            {/if}
            {#if rows.refuelZone}
              {@render lanePin(
                zone ? lane.refuelEntry : undefined,
                index,
                t('profiles.refuel_entry'),
              )}
              {@render lanePin(
                zone ? lane.refuelExit : undefined,
                index,
                t('profiles.refuel_exit'),
              )}
            {/if}
            {#each { length: rows.timingPoints }, p (p)}
              {@render lanePin(
                lane.timingPoints[p],
                index,
                t('profiles.timing_point', { number: p + 1 }),
              )}
            {/each}
            {#if rows.trapSensors}
              {@render lanePin(trap ? lane.trapEntry : undefined, index, t('profiles.trap_entry'))}
              {@render lanePin(trap ? lane.trapExit : undefined, index, t('profiles.trap_exit'))}
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneTable()}
  <!-- One row per lane, so that many lanes stay readable: their settings,
       their wiring and, once a lane has any, its further sensors. -->
  {@const rows = laneRows(track.lanes)}
  {@render laneSettings(rows)}
  <div>
    <button
      type="button"
      disabled={track.lanes.length >= MAX_LANES}
      onclick={() => (track = addLane(track))}
    >
      <Plus />{t('profiles.add_lane')}
    </button>
  </div>
  {#if hasWiredDevice(track)}
    <h3 class="subhead">{t('profiles.wiring')}</h3>
    {@render laneWiring()}
    {#if rows.refuelSensor || rows.refuelZone || rows.timingPoints > 0 || rows.trapSensors}
      <h3 class="subhead">{t('profiles.wiring_more')}</h3>
      {@render laneMoreSensors(rows)}
    {/if}
  {/if}
{/snippet}

{@render laneTable()}

<style>
  .lane-table thead th {
    vertical-align: bottom;
  }

  .lane-table thead th small {
    display: block;
    color: var(--muted);
    font-size: var(--text-xs);
    font-weight: normal;
  }

  /* The lane stays in view when the table scrolls sideways. */
  .lane-table tr > th:first-child {
    position: sticky;
    left: 0;
    z-index: 1;
    background: var(--surface);
  }

  .lane-table tbody tr:hover > th:first-child {
    background: var(--row-hover);
  }

  .lane-table tbody th {
    color: inherit;
  }

  /* Holds the hidden heading inside the frame that scrolls. */
  .lane-table thead th {
    position: relative;
  }

  .lane-table td input[type='number'] {
    min-width: 7.5em;
  }

  .lane-table td.name {
    min-width: 11em;
  }

  .lane-table td.choice {
    min-width: 13em;
  }

  .lane-table td.pin {
    min-width: 14em;
  }

  .lane-table td.chaos-kind {
    min-width: 8em;
  }

  /* How a lane refuels and measures its top speed: as wide as the choice
     made, so it is never cut off, but no wider than that (the longest
     choice would make the table needlessly wide); browsers that cannot
     size a select to its choice keep the cell's width. */
  @supports (field-sizing: content) {
    .lane-table td.choice select {
      field-sizing: content;
      min-width: max-content;
    }
  }

  .lane-head {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  /* The lane's colour as a small square before its name, with no number:
     its own class, as the global .lane-swatch is the numbered one of the
     lane choices. */
  .lane-square {
    display: inline-grid;
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 4px;
    background: var(--lane-color);
    border: 1px solid var(--border);
  }

  .not-used {
    color: var(--muted);
  }

  /* Pin and level side by side, the pin's field with its chevron wider. */
  .pin-cell {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
    gap: 6px;
  }

  .stepper {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .stepper .count {
    min-width: 1.5em;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
</style>
