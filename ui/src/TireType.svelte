<script lang="ts">
  // The type of a car's tires, the same everywhere they show: a sun for
  // slicks, a cloud with rain for rain tires, red and pulsing while they
  // are the wrong type for the weather (only red with less motion; the
  // classes `.tire-type` and `.tire-type-wrong` of app.css). Sized by the
  // font size around it.
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Tires, Weather } from './lib/protocol';
  import { tireTypeKey, wrongTires } from './lib/tires';

  let {
    tires,
    weather,
    t,
  }: {
    tires: Tires;
    /** The weather of the run, to tell the wrong type; none for tires
     * planned for a heat, which starts dry. */
    weather?: Weather | null;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const wrong = $derived(wrongTires(tires, weather));
  const name = $derived(
    wrong ? `${t(tireTypeKey(tires))} · ${t('tires.wrong')}` : t(tireTypeKey(tires)),
  );
</script>

<span class="tire-type" class:tire-type-wrong={wrong} title={name} aria-label={name} role="img">
  {#if tires.rain}<CloudRain size="1em" />{:else}<Sun size="1em" />{/if}
</span>
