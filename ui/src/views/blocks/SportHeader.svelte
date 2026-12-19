<script lang="ts">
  // The head of the sport dials: the logos and the session on the left;
  // the weather, the state (while the run is not running) and the race
  // clock on the right, a little smaller than the TV big screen's. The
  // block `sport-header`, the first part of the sport dials; its dials are
  // `sport-dials` (SportDials.svelte). Sizes count in pixels of the
  // 1600 × 900 draft (`--v`, set by the view around it).
  import Logo from '../../Logo.svelte';
  import TrackLogo from '../../TrackLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';
  import { clockText, raceClock } from '../../lib/views/clock';

  let { snapshot, trackLogo = null, t }: Pick<ViewProps, 'snapshot' | 'trackLogo' | 't'> = $props();

  const clock = $derived(raceClock(snapshot));
</script>

<header class="view-head">
  <div class="title">
    <Logo height="calc(44 * var(--v))" />
    <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(44 * var(--v))" />
    <div class="session">
      {sessionTitle(snapshot, t)}
    </div>
  </div>
  <div class="title">
    <WeatherBanner weather={snapshot.weather} {t} />
    {#if snapshot.state !== 'running'}
      <div class="state-badge" class:paused={snapshot.state === 'paused'}>
        {t(`status.${snapshot.state}`)}
      </div>
    {/if}
    <div class="clock mono">
      {clockText(clock)}
    </div>
  </div>
</header>
