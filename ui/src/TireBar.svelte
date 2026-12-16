<script lang="ts">
  // A car's tires drawn as the tank is (`FuelBar.svelte`, the same colours
  // and sizes), with an icon of their type in front: a sun for slicks, a
  // cloud with rain for rain tires.
  import CloudRain from '@lucide/svelte/icons/cloud-rain';
  import Sun from '@lucide/svelte/icons/sun';
  import type { MessageKey, Params } from './lib/i18n';
  import type { TireRules, Tires } from './lib/protocol';
  import { tireState, tireTypeKey } from './lib/tires';

  let {
    tires,
    rules,
    t,
    label = false,
    bare = false,
  }: {
    tires: Tires;
    rules: TireRules | null | undefined;
    t: (key: MessageKey, params?: Params) => string;
    /** Writes "Tires" in front of the bar. */
    label?: boolean;
    /** Draws only the icon and the bar. */
    bare?: boolean;
  } = $props();

  const state = $derived(tireState(tires, rules));
  const type = $derived(t(tireTypeKey(tires)));
</script>

<div class="tires tires-{state.level}" class:changing={tires.changing_ms !== null}>
  {#if label}<span class="label">{t('tires.label')}</span>{/if}
  <span class="type" title={type} aria-label={type} role="img">
    {#if tires.rain}<CloudRain size="1em" />{:else}<Sun size="1em" />{/if}
  </span>
  <span
    class="bar"
    role="meter"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={tires.percent}
    aria-label={t('tires.label')}
  >
    <span class="level" style:width="{tires.percent}%"></span>
  </span>
  {#if !bare}
    <span class="percent">{tires.percent} %</span>
    {#if state.note}<span class="note">{t(state.note)}</span>{/if}
  {/if}
</div>

<style>
  .tires {
    display: flex;
    align-items: center;
    gap: 0.5em;
    --fuel-color: var(--fuel-ok);
  }

  .tires-low {
    --fuel-color: var(--fuel-low);
  }

  .tires-empty {
    --fuel-color: var(--fuel-empty);
  }

  .label {
    color: var(--muted);
  }

  .type {
    display: inline-flex;
    color: var(--muted);
  }

  .bar {
    flex: 1;
    min-width: var(--fuel-bar-min, 3em);
    height: var(--fuel-bar-height, 0.5em);
    border-radius: calc(var(--fuel-bar-height, 0.5em) / 2);
    background: var(--fuel-track);
    overflow: hidden;
  }

  .level {
    display: block;
    height: 100%;
    background: var(--fuel-color);
    transition: width 0.1s linear;
  }

  .changing .level {
    animation: pulse 1s ease-in-out infinite;
  }

  .percent {
    font-variant-numeric: tabular-nums;
    min-width: 3.5ch;
    text-align: right;
  }

  .tires-low .percent,
  .tires-empty .percent,
  .note {
    color: var(--fuel-color);
  }

  .note {
    font-size: 0.85em;
    font-weight: 600;
  }

  @keyframes pulse {
    50% {
      opacity: 0.55;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .level {
      transition: none;
    }

    .changing .level {
      animation: none;
    }
  }
</style>
