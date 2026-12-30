<script lang="ts">
  // The head of the sports gauges: the logo and the session on the left;
  // the weather, the state (while the run is not running) and the race
  // clock on the right, a little smaller than the TV big screen's. The
  // block `sport-header`, the first part of the sports gauges; its dials are
  // `sport-dials` (SportDials.svelte). Sizes count in pixels of the
  // 1600 × 900 draft (`--v`, set by the view around it).
  import { stateKey } from '../../lib/meeting';
  import RaceLogo from '../RaceLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';
  import { clockText, raceClock } from '../../lib/views/clock';
  import { runningClock } from '../../lib/views/runningClock.svelte';

  let {
    snapshot,
    replay = null,
    trackLogo = null,
    showLogo = true,
    t,
  }: Pick<ViewProps, 'snapshot' | 'replay' | 'trackLogo' | 'showLogo' | 't'> = $props();

  const running = runningClock(
    () => snapshot,
    () => replay,
  );
  const clock = $derived(raceClock(snapshot, running.elapsedMs));
</script>

<header class="view-head">
  <div class="title">
    {#if showLogo}
      <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(44 * var(--v))" />
    {/if}
    <div class="session">
      {sessionTitle(snapshot, t)}
    </div>
  </div>
  <div class="title">
    <WeatherBanner weather={snapshot.weather} {t} />
    {#if snapshot.state !== 'running'}
      <div class="state-badge" class:paused={snapshot.state === 'paused'}>
        {t(stateKey(snapshot))}
      </div>
    {/if}
    <div class="clock mono">
      {clockText(clock)}
    </div>
  </div>
</header>
