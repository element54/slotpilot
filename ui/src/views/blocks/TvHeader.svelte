<script lang="ts">
  // The head of the TV big screen: the logo and the session on the left;
  // the weather, the state and the race clock on the right. As the block
  // `header`, each part can be switched off (lib/blocks/header.ts); all show
  // by default, as on the TV big screen. Sizes count in pixels of the
  // 1600 × 900 draft (`--v`, set by the view around it).
  import { stateKey } from '../../lib/meeting';
  import RaceLogo from '../RaceLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';
  import { clockText, raceClock } from '../../lib/views/clock';
  import { runningClock } from '../../lib/views/runningClock.svelte';
  import { stateTone } from '../../lib/blocks/status';
  import { headerParts } from '../../lib/blocks/header';
  import type { FormValues } from '../../lib/form/described';
  import StateBadge from '../StateBadge.svelte';

  let {
    snapshot,
    replay = null,
    trackLogo = null,
    showLogo = true,
    options = {},
    t,
  }: Pick<ViewProps, 'snapshot' | 'replay' | 'trackLogo' | 'showLogo' | 't'> & {
    /** The block's own settings: the parts shown. */
    options?: Readonly<FormValues>;
  } = $props();

  const parts = $derived(headerParts(options));
  const running = runningClock(
    () => (parts.clock ? snapshot : null),
    () => replay,
  );
  const clock = $derived(raceClock(snapshot, running.elapsedMs));
</script>

<header class="view-head">
  <div class="title">
    {#if parts.logos && showLogo}
      <RaceLogo track={trackLogo} name={snapshot.track.name} height="calc(56 * var(--v))" />
    {/if}
    {#if parts.session}
      <div class="session">
        {sessionTitle(snapshot, t)}
      </div>
    {/if}
  </div>
  <div class="title">
    {#if parts.weather}<WeatherBanner weather={snapshot.weather} {t} />{/if}
    {#if parts.state}
      <StateBadge text={t(stateKey(snapshot))} tone={stateTone(snapshot.state)} />
    {/if}
    {#if parts.clock}
      <div class="clock mono">
        {clockText(clock)}
      </div>
    {/if}
  </div>
</header>
