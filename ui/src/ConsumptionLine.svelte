<script lang="ts">
  // Fuel or tire wear by driving style beside a tank or tires: what the
  // last lap used, green when economical and red when thirsty, and about
  // how many laps are left (`range`), or `label` in front instead.
  import { consumptionText } from './lib/consumption';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Consumption } from './lib/protocol';

  let {
    consumption,
    kind,
    t,
    range = true,
  }: {
    consumption: Consumption;
    kind: 'fuel' | 'tires';
    t: (key: MessageKey, params?: Params) => string;
    /** Says about how many laps are left; else "Last lap" in front. */
    range?: boolean;
  } = $props();

  const text = $derived(consumptionText(consumption, kind));
</script>

<span class="consumption">
  {#if !range}<span class="label">{t('consumption.last_lap_label')}</span>{/if}
  <span class="lap-use thirst-{text.thirst}" title={t(text.thirstKey)}>
    {t(text.lap.key, text.lap.params)}
  </span>
  {#if range}<span class="range">· {t(text.range.key, text.range.params)}</span>{/if}
</span>

<style>
  .consumption {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.35em;
  }

  .label,
  .range {
    color: var(--muted);
  }

  .lap-use {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }

  .thirst-economical {
    color: var(--personal-best);
  }

  .thirst-thirsty {
    color: var(--slower);
  }
</style>
