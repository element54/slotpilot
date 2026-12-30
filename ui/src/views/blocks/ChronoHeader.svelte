<script lang="ts">
  // The head of the chronograph: the logo, the session, the state (while
  // the run is not running) and the weather on the left; the legend of the
  // marks on the watches (the best lap, the last lap) on the right, all
  // smaller than on the other views. The block `chrono-header`, the first
  // part of the chronograph; its watches are `chrono-watches`
  // (ChronoWatches.svelte). Sizes count in pixels of the 1600 × 900 draft
  // (`--v`, set by the view around it).
  import { stateKey } from '../../lib/meeting';
  import RaceLogo from '../RaceLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';

  let {
    snapshot,
    trackLogo = null,
    showLogo = true,
    t,
  }: Pick<ViewProps, 'snapshot' | 'trackLogo' | 'showLogo' | 't'> = $props();
</script>

<header class="view-head">
  <div class="title">
    {#if showLogo}
      <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(36 * var(--v))" />
    {/if}
    <div class="session">
      {sessionTitle(snapshot, t)}
    </div>
    {#if snapshot.state !== 'running'}
      <div class="state-badge" class:paused={snapshot.state === 'paused'}>
        {t(stateKey(snapshot))}
      </div>
    {/if}
    <WeatherBanner weather={snapshot.weather} {t} />
  </div>
  <div class="legend">
    <span><span class="key best"></span>{t('chrono.best')}</span>
    <span><span class="key last"></span>{t('view.last_lap')}</span>
  </div>
</header>

<style>
  /* The chronograph's head is smaller than the other views', the weather's
     pill too. */
  .view-head :global(.state-badge) {
    font-size: calc(16 * var(--v));
  }

  .legend {
    display: flex;
    gap: calc(24 * var(--v));
    font-size: calc(16 * var(--v));
    color: var(--muted);
    white-space: nowrap;
  }

  .legend > span {
    display: flex;
    align-items: center;
    gap: calc(8 * var(--v));
  }

  .key {
    width: calc(18 * var(--v));
    height: calc(6 * var(--v));
    border-radius: calc(3 * var(--v));
  }

  .key.best {
    background: var(--fastest);
  }

  .key.last {
    background: var(--faint);
  }
</style>
