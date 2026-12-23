<script lang="ts">
  // The head of the lane boards: the track's name and the weather on the
  // left, the track record and the logo on the right. The weather shows
  // while the run has any, so also that it is dry. The block
  // `boards-header`, the first part of the lane boards; below it are
  // `lane-boards` (LaneBoards.svelte) and `boards-footer`
  // (BoardsFooter.svelte). Sizes count in pixels of the 1600 × 900 draft
  // (`--v`, set by the view around it).
  import Sun from '@lucide/svelte/icons/sun';
  import RaceLogo from '../RaceLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import { formatLapTime } from '../../lib/format';
  import { weatherBanner } from '../../lib/tires';
  import type { ViewProps } from '../../lib/views/props';

  let {
    snapshot,
    trackLogo = null,
    showLogo = true,
    t,
  }: Pick<ViewProps, 'snapshot' | 'trackLogo' | 'showLogo' | 't'> = $props();

  const dry = $derived(snapshot.weather !== undefined && weatherBanner(snapshot.weather) === null);
</script>

<header class="boards-part">
  <div class="track">{snapshot.track.name}</div>
  <WeatherBanner weather={snapshot.weather} {t} />
  {#if dry}
    <div class="state-badge" role="status">
      <Sun size="1.2em" /><span>{t('boards.dry')}</span>
    </div>
  {/if}
  <div class="record">
    {t('boards.track_record')}
    <b>{snapshot.track_record_ms === undefined ? '' : formatLapTime(snapshot.track_record_ms)}</b>
  </div>
  {#if showLogo}
    <div class="logo">
      <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(42 * var(--v))" />
    </div>
  {/if}
</header>

<style>
  header {
    display: flex;
    align-items: center;
    gap: calc(23 * var(--v));
    box-sizing: border-box;
    height: calc(70 * var(--v));
    flex: none;
    padding-left: calc(23 * var(--v));
    background: var(--boards-bar);
    box-shadow: 0 calc(3 * var(--v)) calc(10 * var(--v)) var(--boards-shadow);
    font-size: calc(19 * var(--v));
    font-weight: 700;
    white-space: nowrap;
  }

  .track {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: calc(38 * var(--v));
    font-weight: 800;
    color: var(--boards-title);
    text-shadow: 0 0.03em 0.08em var(--boards-shadow);
  }

  header :global(.state-badge) {
    flex: none;
    border-radius: 0;
    font-weight: 700;
  }

  .record {
    margin-left: auto;
    display: flex;
    align-items: baseline;
    gap: calc(16 * var(--v));
    padding-right: calc(23 * var(--v));
    color: var(--boards-caption);
  }

  .record b {
    min-width: 2.9em;
    font-size: calc(35 * var(--v));
    font-weight: 900;
    line-height: 1;
  }

  .logo {
    align-self: stretch;
    flex: none;
    display: grid;
    place-items: center;
    padding: 0 calc(20 * var(--v));
    background: var(--boards-field);
  }
</style>
