<script lang="ts">
  // A tank or a set of tires as a field of the lane boards: a bar as wide
  // as it is full, with a text on it that turns light where the bar lies
  // under it, and the percent beside it with what the last lap used. In
  // front, what the board puts there (the tires' type). Sized by the board
  // around it (`--u`).
  import type { Snippet } from 'svelte';
  import { consumptionText } from '../lib/consumption';
  import type { Consumption } from '../lib/protocol';
  import type { ViewProps } from '../lib/views/props';

  let {
    kind,
    percent,
    level,
    text,
    label,
    working = false,
    consumption,
    front,
    t,
  }: Pick<ViewProps, 't'> & {
    kind: 'fuel' | 'tires';
    percent: number;
    level: 'ok' | 'low' | 'empty';
    /** What stands on the bar; may be empty. */
    text: string;
    /** What the bar measures, for screen readers. */
    label: string;
    /** Refuelling, or the tires being changed: the bar pulses. */
    working?: boolean;
    /** What the last lap used, by driving style. */
    consumption?: Consumption;
    front?: Snippet;
  } = $props();

  const use = $derived(consumption ? consumptionText(consumption, kind) : null);
</script>

<div class="meter {kind} level-{level}" class:working>
  {#if front}<span class="front">{@render front()}</span>{/if}
  <span
    class="bar"
    role="meter"
    aria-valuemin="0"
    aria-valuemax="100"
    aria-valuenow={percent}
    aria-label={label}
    style:--full="{percent}%"
  >
    <span class="fill"></span>
    <span class="text">{text}</span>
    <span class="text on" aria-hidden="true">{text}</span>
  </span>
  <span class="value">
    <span class="percent">{percent} %</span>
    {#if use}
      <span class="use thirst-{use.thirst}" title={t(use.thirstKey)}>
        −{t(use.lap.key, use.lap.params)}
      </span>
    {/if}
  </span>
</div>

<style>
  .meter {
    --fill: var(--boards-fuel);
    flex: 1;
    min-width: 0;
    display: flex;
    background: var(--boards-field);
    font-weight: 700;
    overflow: hidden;
  }

  .tires {
    --fill: var(--boards-tires);
  }

  .level-low,
  .level-empty {
    --fill: var(--boards-low);
  }

  .front {
    flex: none;
    width: calc(34 * var(--u));
    display: grid;
    place-items: center;
    font-size: calc(24 * var(--u));
  }

  .bar {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: var(--full);
    background: var(--fill);
  }

  .working .fill {
    animation: pulse 1s ease-in-out infinite;
  }

  .text {
    position: absolute;
    inset: 0;
    display: block;
    padding: 0 calc(10 * var(--u));
    align-content: center;
    font-size: calc(var(--meter-text, 17) * var(--u));
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* The same text again over the bar, cut where it ends. */
  .on {
    color: var(--boards-on-fill);
    clip-path: inset(0 calc(100% - var(--full)) 0 0);
  }

  .value {
    flex: none;
    width: calc(72 * var(--u));
    box-sizing: border-box;
    padding-right: calc(9 * var(--u));
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: flex-end;
    line-height: 1.1;
    white-space: nowrap;
  }

  .percent {
    font-size: calc(20 * var(--u));
    font-weight: 800;
  }

  .level-low .percent,
  .level-empty .percent {
    color: var(--boards-bad);
  }

  .use {
    font-size: calc(13 * var(--u));
    color: var(--boards-soft);
  }

  .thirst-economical {
    color: var(--boards-good);
  }

  .thirst-thirsty {
    color: var(--boards-bad);
  }

  @keyframes pulse {
    50% {
      opacity: 0.55;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .working .fill {
      animation: none;
    }
  }
</style>
