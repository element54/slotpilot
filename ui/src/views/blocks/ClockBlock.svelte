<script lang="ts">
  // The block `clock`: the race clock as large as its field allows, what it
  // counts above it, the bar of the time done below it and the weather
  // beside it (WeatherBanner.svelte, as the TV's head shows it, only while
  // it rains or a change comes; lib/blocks/clock.ts).
  import type { FormValues } from '../../lib/form/described';
  import { clockFace } from '../../lib/blocks/clock';
  import type { ViewProps } from '../../lib/views/props';
  import { runningClock } from '../../lib/views/runningClock.svelte';
  import WeatherBanner from '../../WeatherBanner.svelte';
  import BlockBox from './BlockBox.svelte';

  let {
    snapshot,
    replay = null,
    options,
    t,
  }: Pick<ViewProps, 'snapshot' | 'replay' | 't'> & { options: Readonly<FormValues> } = $props();

  const running = runningClock(
    () => snapshot,
    () => replay,
  );
  const face = $derived(clockFace(snapshot, options, running.elapsedMs));
</script>

<BlockBox>
  {#if face.caption}<div class="caption">{t(face.caption)}</div>{/if}
  <div class="time">
    <div class="clock mono">{face.text}</div>
    {#if face.weather}<WeatherBanner weather={snapshot.weather} {t} />{/if}
  </div>
  {#if face.progress !== null}
    <div class="progress"><div style:width="{face.progress * 100}%"></div></div>
  {/if}
</BlockBox>

<style>
  /* The weather's pill on the right of the clock, about half as high. */
  .time {
    display: flex;
    align-items: center;
    gap: calc(16 * var(--v));
    min-width: 0;
  }

  .time :global(.state-badge) {
    flex: none;
    margin-left: auto;
    font-size: min(20cqh, 4cqw, calc(36 * var(--v)));
    background: var(--bg);
  }

  .clock {
    font-size: min(52cqh, 18cqw);
    font-weight: 700;
    line-height: 1.1;
    white-space: nowrap;
  }
</style>
