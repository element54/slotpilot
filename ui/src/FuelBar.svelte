<script lang="ts">
  import { fuelState } from './lib/fuel';
  import type { MessageKey, Params } from './lib/i18n';
  import type { Fuel } from './lib/protocol';

  let {
    fuel,
    t,
    label = false,
    bare = false,
  }: {
    fuel: Fuel;
    t: (key: MessageKey, params?: Params) => string;
    /** Writes "Tank" in front of the bar. */
    label?: boolean;
    /** Draws only the bar; the cockpits show the percent and a hint
     * themselves. */
    bare?: boolean;
  } = $props();

  const state = $derived(fuelState(fuel));
</script>

<div class="fuel fuel-{state.level}" class:refuelling={fuel.refuelling}>
  {#if label}<span class="label">{t('column.fuel')}</span>{/if}
  <span
    class="bar"
    role="meter"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={fuel.percent}
    aria-label={t('column.fuel')}
  >
    <span class="level" style:width="{fuel.percent}%"></span>
  </span>
  {#if !bare}
    <span class="percent">{fuel.percent} %</span>
    {#if state.note}<span class="note">{t(state.note)}</span>{/if}
  {/if}
</div>

<style>
  .fuel {
    display: flex;
    align-items: center;
    gap: 0.5em;
    --fuel-color: var(--fuel-ok);
  }

  .fuel-low {
    --fuel-color: var(--fuel-low);
  }

  .fuel-empty {
    --fuel-color: var(--fuel-empty);
  }

  .label {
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

  .refuelling .level {
    animation: pulse 1s ease-in-out infinite;
  }

  .percent {
    font-variant-numeric: tabular-nums;
    min-width: 3.5ch;
    text-align: right;
    white-space: nowrap;
  }

  .fuel-low .percent,
  .fuel-empty .percent,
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

    .refuelling .level {
      animation: none;
    }
  }
</style>
