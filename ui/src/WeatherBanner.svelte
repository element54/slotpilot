<script lang="ts">
  // The weather on top of a race view and in race control, as a state
  // pill: shown while it rains or a change comes, nothing while it is dry
  // and quiet.
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Weather } from './lib/protocol';
  import { weatherBanner } from './lib/tires';

  let {
    weather,
    t,
  }: {
    weather: Weather | undefined;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const banner = $derived(weatherBanner(weather));
</script>

{#if banner}
  <div class="state-badge weather" class:wet={banner.rain} role="status">
    {#if banner.rain}<CloudRain size="1.2em" />{:else}<Sun size="1.2em" />{/if}
    <span>{t(banner.key, banner.params)}</span>
  </div>
{/if}

<style>
  /* The shape is the state pill's (`.state-badge` in app.css). */
  .wet {
    color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
</style>
