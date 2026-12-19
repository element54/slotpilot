<script lang="ts">
  // The block `ticker`: a band of the newest race events of the view's log,
  // newest first and in the colour of the TV's newest event, in the look of
  // the TV's foot (lib/blocks/ticker.ts). When they are wider than the band
  // and it should run, they run from right to left, twice in a row so that
  // the band never shows a gap, at the same speed however many there are;
  // not for those who asked their system for less motion. Its text has a
  // size in design pixels, so it has a height of its own in a row of
  // `fit_rows`.
  import type { FormValues } from '../../lib/form/described';
  import type { MessageKey, Params } from '../../lib/i18n';
  import { tickerItems, tickerRuns, tickerSeconds } from '../../lib/blocks/ticker';
  import type { ViewLogEntry } from '../../lib/views/viewApi';

  let {
    log,
    options,
    unit,
    t,
  }: {
    log: readonly ViewLogEntry[];
    options: Readonly<FormValues>;
    /** The CSS pixels of a design pixel. */
    unit: number;
    t: (key: MessageKey, params?: Params) => string;
  } = $props();

  const items = $derived(tickerItems(log, options));
  let band = $state(0);
  let width = $state(0);
  const runs = $derived(tickerRuns(options, width, band));
</script>

{#snippet run(hidden: boolean)}
  <div class="run" aria-hidden={hidden ? 'true' : undefined}>
    {#each items as item, index (item.id)}
      <span class:newest={index === 0}>{item.text}</span>
    {/each}
  </div>
{/snippet}

<div class="ticker" bind:clientWidth={band}>
  {#if items.length === 0}
    <span class="none">{t('blocks.ticker.none')}</span>
  {:else}
    <div class="track" class:runs style:--seconds="{tickerSeconds(width, unit)}s">
      <div class="measure" bind:clientWidth={width}>{@render run(false)}</div>
      {#if runs}{@render run(true)}{/if}
    </div>
  {/if}
</div>

<style>
  .ticker {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    min-height: calc(26 * var(--v));
    font-size: calc(20 * var(--v));
    color: var(--fg);
    background: var(--surface);
    border-radius: calc(12 * var(--v));
    padding: calc(14 * var(--v)) 0;
    white-space: nowrap;
    overflow: hidden;
  }

  .none {
    padding: 0 calc(24 * var(--v));
    color: var(--muted);
  }

  .track {
    display: flex;
    flex: none;
  }

  .runs {
    animation: ticker var(--seconds) linear infinite;
  }

  .measure {
    display: flex;
    flex: none;
  }

  .run {
    display: flex;
    flex: none;
    gap: calc(48 * var(--v));
    padding: 0 calc(24 * var(--v));
  }

  .newest {
    color: var(--highlight);
  }

  @keyframes ticker {
    from {
      transform: translateX(0);
    }
    to {
      transform: translateX(-50%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .runs {
      animation: none;
    }
  }
</style>
