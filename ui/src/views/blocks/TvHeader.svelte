<script lang="ts">
  // The head of the TV big screen: the logos and the session on the left;
  // the weather, the state and the race clock on the right. Sizes count in
  // pixels of the 1600 × 900 draft (`--v`, set by the view around it).
  import Logo from '../../Logo.svelte';
  import TrackLogo from '../../TrackLogo.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import type { ViewProps } from '../../lib/views/props';
  import { sessionTitle } from '../../lib/session';
  import { clockText, raceClock } from '../../lib/views/clock';
  import { stateTone } from '../../lib/blocks/status';
  import StateBadge from '../StateBadge.svelte';

  let { snapshot, trackLogo = null, t }: Pick<ViewProps, 'snapshot' | 'trackLogo' | 't'> = $props();

  const clock = $derived(raceClock(snapshot));
</script>

<header class="view-head">
  <div class="title">
    <Logo height="calc(56 * var(--v))" />
    <TrackLogo src={trackLogo} name={snapshot.track.name} height="calc(56 * var(--v))" />
    <div class="session">
      {sessionTitle(snapshot, t)}
    </div>
  </div>
  <div class="title">
    <WeatherBanner weather={snapshot.weather} {t} />
    <StateBadge text={t(`status.${snapshot.state}`)} tone={stateTone(snapshot.state)} />
    <div class="clock mono">
      {clockText(clock)}
    </div>
  </div>
</header>
