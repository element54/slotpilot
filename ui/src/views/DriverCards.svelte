<script lang="ts">
  // The cards of the driver cockpits (cockpit and columns) beside or below
  // the last lap: tank, tires, penalties, next driver change, pit stops,
  // the car ahead or the fastest lap, and the speed. The weather, the same
  // for all lanes, is not one of them: the cockpits show it once. Sized in the view's draft
  // pixel, --u; the view sets the cards' padding and corner and the size of
  // the big values (--card-padding, --card-radius, --card-big) and the
  // tank's bar (--fuel-bar-height).
  import { shownName } from '../lib/driverNames';
  import ConsumptionLine from '../ConsumptionLine.svelte';
  import FuelBar from '../FuelBar.svelte';
  import TireBar from '../TireBar.svelte';
  import TireType from '../TireType.svelte';
  import { tireState, tiresWear, tireTypeKey, tireWeather, wrongTires } from '../lib/tires';
  import { isRace } from '../lib/protocol';
  import { formatCountdown, formatLapTime } from '../lib/format';
  import { fuelState } from '../lib/fuel';
  import { isDriven, laneLabel, laneNumber } from '../lib/lanes';
  import { penaltyBadges } from '../lib/penalties';
  import { pitOpenHint } from '../lib/pits';
  import type { MessageKey } from '../lib/i18n';
  import type { Tires } from '../lib/protocol';
  import type { ViewProps } from '../lib/views/props';
  import { gapLabel } from '../lib/session';
  import { carAhead, fuelHint } from '../lib/views/cockpit';
  import { formatSpeed, lapSpeeds } from '../lib/views/speed';
  import { fastestLap, offMeanText, spreadText, type ViewRow } from '../lib/views/standings';

  let {
    snapshot,
    lane,
    entry,
    speed,
    t,
    pair = false,
    aheadLane = false,
  }: Pick<ViewProps, 'snapshot' | 'speed' | 't'> & {
    /** The driver's lane, counted from 0. */
    lane: number;
    entry: ViewRow | undefined;
    /** Puts the car ahead and the speed side by side, equally high. */
    pair?: boolean;
    /** Names the lane of the car ahead too, if its driver is named. */
    aheadLane?: boolean;
  } = $props();

  const name = (lane: number) => laneLabel(snapshot.track.lanes, lane, t);
  const info = $derived(snapshot.track.lanes[lane]);
  const fastest = $derived(fastestLap(snapshot.standings));
  const ranked = $derived(snapshot.state !== 'setup');
  const race = $derived(isRace(snapshot.kind));
  const ahead = $derived(race && ranked ? carAhead(snapshot.standings, lane) : null);
  const speeds = $derived(lapSpeeds(snapshot, lane, entry, speed));
  const badges = $derived(entry ? penaltyBadges(entry, t) : []);
  const aheadText = $derived(ahead ? gapLabel(ahead.gap, t) || '–' : '');
  const leadingText = $derived(ranked && entry && entry.laps > 0 ? t('cockpit.leading') : '–');
</script>

{#snippet rivals()}
  <div class="driver-card">
    {#if entry?.consistency}
      <!-- A consistency race: how evenly the driver laps, not the car ahead. -->
      <div class="driver-card-label">{t('view.spread')}</div>
      <div class="big mono">{spreadText(entry.consistency)}</div>
      {#if entry.consistency.last_off_mean_ms !== null}
        <div class="hint">
          {t('view.last_off_mean', { time: offMeanText(entry.consistency.last_off_mean_ms) })}
        </div>
      {/if}
    {:else if race}
      <div class="driver-card-label">{t('cockpit.ahead')}</div>
      {#if ahead}
        <div class="big mono" style:--letters={aheadText.length}>{aheadText}</div>
        <div class="hint">
          {[name(ahead.lane), aheadLane && isDriven(info) ? laneNumber(t, ahead.lane + 1) : null]
            .filter(Boolean)
            .join(' · ')}
        </div>
      {:else}
        <div class="big" style:--letters={leadingText.length}>{leadingText}</div>
      {/if}
    {:else}
      <div class="driver-card-label">{t('cockpit.fastest_lap')}</div>
      {#if fastest}
        <div class="big mono" class:own-fastest={fastest.lane === lane}>
          {formatLapTime(fastest.ms)}
        </div>
        <div class="hint">{name(fastest.lane)}</div>
      {:else}
        <div class="big">{t('cockpit.no_time')}</div>
      {/if}
    {/if}
  </div>

  {#if speeds}
    <div class="driver-card">
      <div class="driver-card-label">{t('view.speed_last')}</div>
      <div class="big mono">
        {formatSpeed(speeds.last)}<span class="unit">&nbsp;{t('view.kmh')}</span>
      </div>
      {#if speeds.best}
        <div class="hint">
          {t('view.speed_best', { speed: formatSpeed(speeds.best) })}
        </div>
      {/if}
    </div>
  {/if}
{/snippet}

{#if entry?.fuel}
  {@const hint = fuelHint(entry.fuel, info?.refuel)}
  <div class="driver-card tank fuel-{fuelState(entry.fuel).level}">
    <div class="tank-top">
      <div class="driver-card-label">{t('cockpit.fuel')}</div>
      <div class="percent mono">{entry.fuel.percent} %</div>
    </div>
    <FuelBar fuel={entry.fuel} {t} bare />
    {#if entry.fuel.consumption}
      <div class="hint">
        <ConsumptionLine consumption={entry.fuel.consumption} kind="fuel" {t} range={false} />
      </div>
    {/if}
    <div class="hint">{t(hint.key, hint.params)}</div>
  </div>
{/if}

{#snippet tireHint(tires: Tires, note: MessageKey | null)}
  <div class="hint">
    {t(tireTypeKey(tires))}{#if wrongTires(tires, tireWeather(snapshot))}&nbsp;· {t(
        'tires.wrong',
      )}{/if}{#if note}&nbsp;· {t(note)}{/if}
  </div>
{/snippet}

{#if entry?.tires}
  {@const state = tireState(entry.tires, snapshot.tires)}
  {#if tiresWear(snapshot.tires)}
    <!-- The tires as the tank: the same card, bar and colours. -->
    <div class="driver-card tank fuel-{state.level}">
      <div class="tank-top">
        <div class="driver-card-label">{t('tires.label')}</div>
        <div class="percent mono">{entry.tires.percent} %</div>
      </div>
      <TireBar
        tires={entry.tires}
        rules={snapshot.tires}
        weather={tireWeather(snapshot)}
        {t}
        bare
      />
      {#if entry.tires.consumption}
        <div class="hint">
          <ConsumptionLine consumption={entry.tires.consumption} kind="tires" {t} />
        </div>
      {/if}
      {@render tireHint(entry.tires, state.note)}
    </div>
  {:else}
    <!-- Tires without wear: their type alone. -->
    <div class="driver-card">
      <div class="driver-card-label">{t('tires.label')}</div>
      <div class="big"><TireType tires={entry.tires} weather={tireWeather(snapshot)} {t} /></div>
      {@render tireHint(entry.tires, state.note)}
    </div>
  {/if}
{/if}

{#if entry && (entry.penalty_ms > 0 || badges.length > 0)}
  <div class="driver-card penalties" class:urgent={entry.stop_and_go !== null}>
    <div class="driver-card-label">{t('cockpit.penalties')}</div>
    {#if entry.penalty_ms > 0}
      <div class="big mono">+{formatLapTime(entry.penalty_ms)}</div>
    {/if}
    {#each badges as badge (badge)}
      <div class="hint">{badge}</div>
    {/each}
  </div>
{/if}

{#if entry?.next_change}
  <div class="driver-card pits" class:urgent={entry.next_change.in_ms <= 60_000}>
    <div class="driver-card-label">{t('cockpit.next_change')}</div>
    <div class="big mono">{formatCountdown(entry.next_change.in_ms)}</div>
    <div class="hint">{shownName(entry.next_change.driver)}</div>
  </div>
{/if}

{#if entry && (entry.pit_stops > 0 || entry.pit_stops_open !== null)}
  {@const open = pitOpenHint(entry, t)}
  <div class="driver-card pits" class:urgent={(entry.pit_stops_open ?? 0) > 0}>
    <div class="driver-card-label">{t('pits.title')}</div>
    <div class="big mono">{entry.pit_stops}</div>
    {#if open}<div class="hint">{open}</div>{/if}
  </div>
{/if}

{#if pair}
  <div class="pair">{@render rivals()}</div>
{:else}
  {@render rivals()}
{/if}

<style>
  .big {
    font-size: var(--card-big);
    font-weight: 800;
    white-space: nowrap;
  }

  .hint {
    font-size: calc(16 * var(--u));
    color: var(--muted);
    line-height: 1.35;
  }

  .unit {
    font-size: 0.45em;
    font-weight: 600;
    color: var(--muted);
  }

  .own-fastest {
    color: var(--fastest);
  }

  .penalties {
    border: calc(3 * var(--u)) solid var(--highlight);
  }

  .penalties.urgent {
    border-color: var(--slower);
  }

  .pits.urgent {
    border: calc(3 * var(--u)) solid var(--highlight);
  }

  .tank {
    --fuel-color: var(--fuel-ok);
    gap: calc(10 * var(--u));
    border: calc(2 * var(--u)) solid transparent;
    /* In a narrow card the bar takes what the tires' icon leaves. */
    --fuel-bar-min: 0;
  }

  /* As large as the bar beside it on a large screen. */
  .tank :global(.tire-type) {
    font-size: max(1em, calc(32 * var(--u)));
  }

  .tank.fuel-low {
    --fuel-color: var(--fuel-low);
  }

  .tank.fuel-empty {
    --fuel-color: var(--fuel-empty);
  }

  .tank.fuel-low,
  .tank.fuel-empty {
    border-color: var(--fuel-color);
    background: color-mix(in srgb, var(--fuel-color) 14%, var(--surface));
  }

  .tank-top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .percent {
    font-size: var(--card-big);
    font-weight: 800;
    color: var(--fuel-color);
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(0, 1fr));
    gap: calc(14 * var(--u));
  }

  /* As high with a hint below as without, so the columns line up. */
  .pair .driver-card {
    min-height: calc(110 * var(--u));
  }

  /* A long gap ("+1 lap") smaller where half of the column is too narrow for
     it: the column (100cqw) without the gap and the cards' padding, for
     letters 0.6 of their size wide. */
  .pair .driver-card:not(:only-child) .big {
    font-size: min(
      var(--card-big),
      calc((100cqw - 102 * var(--u)) / 2 / (0.6 * var(--letters, 5)))
    );
  }
</style>
