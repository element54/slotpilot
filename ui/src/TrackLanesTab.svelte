<script lang="ts">
  // The lanes tab of the track profile editor: a table of the lanes'
  // settings, one of their wiring and one of their further sensors.

  import type { Snippet } from 'svelte';
  import HelpTip from './HelpTip.svelte';
  import PinHint from './PinHint.svelte';
  import type { MessageKey, Params } from './lib/i18n';
  import { limitParams } from './lib/limits';
  import {
    addTimingPoint,
    maxLanes,
    maxTimingPoints,
    hasLevels,
    onControlUnit,
    pinHasLevel,
    refuelKinds,
    speedTrapKinds,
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
    devicePin: Snippet<[form: PinForm, label: string, use: 'input' | 'output', levels?: boolean]>;
  }

  let { t, track = $bindable(), seen, pinHeading, devicePin }: Props = $props();

  /** A Control Unit as the main device times the lanes itself: no pins,
   * at most its six cars and two timing points of its check lanes. */
  const controlUnit = $derived(onControlUnit(track));

  /** Whether the pins of any device have levels to choose. */
  const anyLevels = $derived(track.devices.some((device) => hasLevels(device.kind)));

  /** What a pin's fields hold: its number and, with levels, the level. */
  const pinHeadingWith = (level: MessageKey) =>
    anyLevels ? `${pinHeading} · ${t(level)}` : pinHeading;

  /** A number input's value; `null` while empty or not a number. */
  function numberOf(input: HTMLInputElement): number | null {
    return Number.isNaN(input.valueAsNumber) ? null : input.valueAsNumber;
  }

  /** The width of the tab, for how the tables show their lanes. */
  let width = $state(0);

  /** Below this width each lane is a card, as on a phone. */
  const CARD_WIDTH = 700;

  /** Below this width so are its pins, which need less. */
  const PIN_CARD_WIDTH = 480;

  /** The width the settings take with one line per lane: more with the
   * columns of a top speed and the longest choice of how to refuel. */
  function settingsWidth(rows: ReturnType<typeof laneRows>): number {
    const more = (rows.trapSensors ? 1 : 0) + (rows.trapSector ? 2 : 0);
    return 1340 + more * 150 + (rows.refuelZone ? 170 : 0);
  }

  /** The width a table of pins takes with one line per lane. */
  const pinsWidth = (pins: number) => 100 + pins * 250;

  /** How many pins the further sensors have columns for. */
  function sensorColumns(rows: ReturnType<typeof laneRows>): number {
    return (
      (rows.refuelSensor ? 1 : 0) +
      (rows.refuelZone ? 2 : 0) +
      rows.timingPoints +
      (rows.trapSensors ? 2 : 0)
    );
  }
</script>

<!-- One input or output of a lane: its number (empty: not wired) and the
     level at which it is active or on, where its device has levels. -->
{#snippet pinCell(form: PinForm, label: string, level: MessageKey, levels = false)}
  <!-- A pin of a lane in one cell: number and level side by side. -->
  {@const use = level === 'profiles.level.on' ? 'output' : 'input'}
  <div class="pin-cell">
    {@render devicePin(form, label, use, levels)}
    {#if pinHasLevel(track, form)}
      <select bind:value={form.level} aria-label={`${label}: ${t(level)}`}>
        <option value="low">{t('profiles.level.low')}</option>
        <option value="high">{t('profiles.level.high')}</option>
      </select>
    {/if}
  </div>
  <PinHint
    {t}
    device={track.devices.find((device) => device.id === form.device)}
    pins={seen[form.device]?.pins ?? []}
    number={form.number}
    {use}
    named={track.devices.length > 1}
  />
{/snippet}

{#snippet pinHead(label: string, level: MessageKey)}
  <th scope="col">
    {label}
    <small>{pinHeadingWith(level)}</small>
  </th>
{/snippet}

{#snippet pinLabel(label: string, level: MessageKey)}
  <!-- The same beside a pin where no heading is above it. -->
  <span class="field-label" aria-hidden="true">
    {label} <small>{pinHeadingWith(level)}</small>
  </span>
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

{#snippet lanePin(form: PinForm | undefined, index: number, name: string, levels = false)}
  <!-- An input of a lane; a dash where the lane does not use it. -->
  {#if form}
    <td class="pin">
      {@render pinLabel(name, 'profiles.level.active')}
      {@render pinCell(
        form,
        `${t('profiles.lane', { number: index + 1 })}, ${name}`,
        'profiles.level.active',
        levels,
      )}
    </td>
  {:else}
    {@render notUsed()}
  {/if}
{/snippet}

{#snippet timingHelp()}
  <HelpTip {t} topic={t('profiles.timing_points_row')} text={t('profiles.timing_hint')} />
{/snippet}

{#snippet fieldLabel(text: string)}
  <!-- What a field is, beside or above it where no heading is above it; the
       field itself is named with its lane. -->
  <span class="field-label" aria-hidden="true">{text}</span>
{/snippet}

{#snippet laneSettings(rows: ReturnType<typeof laneRows>)}
  <!-- One line per lane, two where the table has less room, and a card on a
       phone: always the same cells. -->
  <div class="table-frame">
    <table
      class="lane-table settings"
      class:lines={width < settingsWidth(rows)}
      class:cards={width < CARD_WIDTH}
    >
      <thead>
        <tr>
          <th scope="col" class="lane">{t('column.lane')}</th>
          <th scope="col" class="name">{t('profiles.lane_name')}</th>
          <th scope="col" class="color">{t('profiles.lane_color')}</th>
          <th scope="col" class="min-lap">{t('profiles.min_lap_s')}</th>
          <th scope="col" class="length">{t('profiles.length_cm')}</th>
          <th scope="col" class="second">{t('profiles.refuel')}</th>
          <th scope="col" class="second">
            {t('profiles.timing_points_row')}<span class="head-help">{@render timingHelp()}</span>
          </th>
          <th scope="col" class="second">{t('profiles.speed_trap')}</th>
          {#if rows.trapSensors}
            <th scope="col" class="second">{t('profiles.trap_distance_cm')}</th>
          {/if}
          {#if rows.trapSector}
            <th scope="col" class="second">{t('profiles.trap_sector')}</th>
            <th scope="col" class="second">{t('profiles.trap_length_cm')}</th>
          {/if}
          <th scope="col" class="delete">
            <span class="visually-hidden">{t('profiles.remove_lane')}</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            <td class="name">
              {@render fieldLabel(t('profiles.lane_name'))}
              <input
                bind:value={lane.name}
                aria-label={`${label}: ${t('profiles.lane_name')}`}
                placeholder={t('profiles.lane_name_hint', { number: index + 1 })}
                autocomplete="off"
              />
            </td>
            <td class="color">
              {@render fieldLabel(t('profiles.lane_color'))}
              <input
                type="color"
                bind:value={lane.color}
                aria-label={`${label}: ${t('profiles.lane_color')}`}
              />
            </td>
            <td class="min-lap">
              {@render fieldLabel(t('profiles.min_lap_s'))}
              <input
                type="number"
                min="0.001"
                step="any"
                aria-label={`${label}: ${t('profiles.min_lap_s')}`}
                value={lane.minLapS ?? ''}
                oninput={(e) => (lane.minLapS = numberOf(e.currentTarget))}
              />
            </td>
            <td class="length">
              {@render fieldLabel(t('profiles.length_cm'))}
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
            <td class="second choice">
              {@render fieldLabel(t('profiles.refuel'))}
              <select bind:value={lane.refuel} aria-label={`${label}: ${t('profiles.refuel')}`}>
                {#each refuelKinds(track, lane.refuel) as kind (kind)}
                  <option value={kind}>{t(`profiles.refuel.${kind}`)}</option>
                {/each}
              </select>
            </td>
            <td class="second points">
              {@render fieldLabel(t('profiles.timing_points_row'))}
              {#if index === 0}<span class="row-help">{@render timingHelp()}</span>{/if}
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
                  disabled={lane.timingPoints.length >= maxTimingPoints(track)}
                  onclick={() => (track = addTimingPoint(track, index))}
                />
              </span>
            </td>
            <td class="second choice">
              {@render fieldLabel(t('profiles.speed_trap'))}
              <select bind:value={lane.trap} aria-label={`${label}: ${t('profiles.speed_trap')}`}>
                {#each speedTrapKinds(track) as kind (kind)}
                  <option value={kind}>{t(`profiles.speed_trap.${kind}`)}</option>
                {/each}
              </select>
            </td>
            {#if rows.trapSensors}
              {#if lane.trap === 'sensors'}
                <td class="second short">
                  {@render fieldLabel(t('profiles.trap_distance_cm'))}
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
                <td class="second short">
                  {@render fieldLabel(t('profiles.trap_sector'))}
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
                <td class="second short">
                  {@render fieldLabel(t('profiles.trap_length_cm'))}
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
            <td class="delete">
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
    <table
      class="lane-table pins"
      class:lines={width < pinsWidth(2)}
      class:cards={width < PIN_CARD_WIDTH}
    >
      <thead>
        <tr>
          <th scope="col">{t('column.lane')}</th>
          {@render pinHead(t('profiles.sensor'), 'profiles.level.active')}
          {@render pinHead(t('profiles.power'), 'profiles.level.on')}
        </tr>
      </thead>
      <tbody>
        {#each track.lanes as lane, index (index)}
          {@const label = t('profiles.lane', { number: index + 1 })}
          <tr>
            {@render laneHead(lane, index)}
            {@render lanePin(lane.sensor, index, t('profiles.sensor'))}
            <td class="pin">
              {@render pinLabel(t('profiles.power'), 'profiles.level.on')}
              {@render pinCell(lane.power, `${label}, ${t('profiles.power')}`, 'profiles.level.on')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/snippet}

{#snippet laneMoreSensors(rows: ReturnType<typeof laneRows>)}
  <div class="table-frame">
    <table
      class="lane-table pins"
      class:lines={width < pinsWidth(sensorColumns(rows))}
      class:cards={width < PIN_CARD_WIDTH}
    >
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
                true,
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
      disabled={track.lanes.length >= maxLanes(track)}
      onclick={() => (track = addLane(track))}
    >
      <Plus />{t('profiles.add_lane')}
    </button>
  </div>
  {#if controlUnit}
    <p class="hint">{t('profiles.carrera_cu.lanes_hint', limitParams)}</p>
  {:else if hasWiredDevice(track)}
    <h3 class="subhead">{t('profiles.wiring')}</h3>
    {@render laneWiring()}
    {#if rows.refuelSensor || rows.refuelZone || rows.timingPoints > 0 || rows.trapSensors}
      <h3 class="subhead">{t('profiles.wiring_more')}</h3>
      {@render laneMoreSensors(rows)}
    {/if}
  {/if}
{/snippet}

<div class="lanes" bind:clientWidth={width}>
  {@render laneTable()}
</div>

<style>
  .lanes {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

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

  /* With less room than its columns take, a table shows each lane on
     several lines, the fields that have no heading above them with a label
     of their own. */
  .field-label,
  .row-help {
    display: none;
  }

  .field-label {
    color: var(--muted);
    font-size: var(--text-md);
    font-weight: 600;
  }

  .lines,
  .lines thead,
  .lines tbody {
    display: block;
  }

  .lines tr {
    --lane-width: 5.5em;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    padding: 8px 12px;
    padding-inline-start: calc(var(--lane-width) + 24px);
    border-bottom: 1px solid var(--border);
  }

  .lines tbody tr:last-child {
    border-bottom: none;
  }

  .lines tbody tr:hover {
    background: var(--row-hover);
  }

  .lines tr > :is(th, td) {
    position: static;
    box-sizing: border-box;
    min-width: 0;
    padding: 2px 0;
    border: none;
    background: none;
  }

  .lines tr > .lane,
  .lines tbody tr > th {
    width: var(--lane-width);
    margin-inline-start: calc(-1 * var(--lane-width) - 12px);
  }

  .settings.lines tr > .name {
    flex: 1;
    min-width: 0;
  }

  .settings.lines tr > .color {
    width: 64px;
  }

  .settings.lines tr > .min-lap {
    width: 160px;
  }

  .settings.lines tr > .length {
    width: 130px;
  }

  .settings.lines tr > .delete {
    width: 40px;
  }

  /* The end of the first line. */
  .settings.lines tbody tr::after {
    content: '';
    order: 1;
    flex-basis: 100%;
  }

  .settings.lines td.second {
    display: flex;
    order: 2;
    align-items: center;
    gap: 8px;
  }

  .settings.lines td.second .field-label {
    display: inline;
    flex: none;
  }

  .settings.lines td.second.choice {
    flex: 1;
    min-width: max-content;
    max-width: 34em;
  }

  .settings.lines td.second.short input {
    width: 7.5em;
  }

  .settings.lines .row-help {
    display: inline;
    margin-inline-start: -6px;
  }

  .settings.lines .head-help,
  .lines td.not-used {
    display: none;
  }

  /* Read out, but shown beside each field instead. */
  .settings.lines th.second {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  .settings.cards thead {
    position: absolute;
    clip-path: inset(50%);
  }

  .settings.cards tbody tr {
    align-items: end;
    gap: 6px 12px;
    padding: 10px 12px;
  }

  .settings.cards tbody tr > th {
    flex: 1;
    align-self: center;
    margin: 0;
  }

  .settings.cards tbody tr > td:not(.delete) {
    order: 2;
  }

  .settings.cards td .field-label {
    display: block;
  }

  /* Beside the colour. */
  .settings.cards tbody tr > .name {
    flex-basis: calc(100% - 76px);
  }

  .settings.cards tbody tr > :is(.min-lap, .length) {
    flex: 1 1 40%;
  }

  .settings.cards td.second:is(.choice, .points) {
    flex-basis: 100%;
    flex-wrap: wrap;
    min-width: 0;
    max-width: none;
    gap: 0 8px;
  }

  .settings.cards td.second.choice .field-label {
    flex-basis: 100%;
  }

  .settings.cards td.second.short {
    display: block;
    flex: 1 1 30%;
  }

  .settings.cards td.second.short input,
  .settings.cards td input[type='number'] {
    width: 100%;
    min-width: 0;
  }

  .settings.cards td.second.choice select {
    min-width: 0;
  }

  /* The pins of a lane, each below its label. */
  .pins.lines thead {
    position: absolute;
    clip-path: inset(50%);
  }

  .pins.lines tbody tr {
    align-items: start;
    gap: 8px 12px;
  }

  .pins.lines tbody tr > th {
    align-self: center;
  }

  .pins.lines td.pin {
    flex: 0 1 15em;
    min-width: 0;
  }

  .pins.lines .field-label {
    display: block;
    margin-bottom: 4px;
  }

  .pins.lines .field-label small {
    font-size: var(--text-xs);
    font-weight: normal;
  }

  .pins.cards.lines tbody tr {
    padding: 10px 12px;
  }

  .pins.cards.lines tbody tr > th {
    margin: 0;
  }

  .pins.cards.lines td.pin {
    flex-basis: 100%;
  }

  /* A lane with none of these sensors. */
  .pins.lines tbody tr:not(:has(> .pin))::after {
    content: '–';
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
