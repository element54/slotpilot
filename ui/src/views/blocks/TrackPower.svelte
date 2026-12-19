<script lang="ts">
  // The bar of the track power: whether the track has power (or, without
  // power relays, whether the run is running) and the state of the run,
  // once across the width of its field. The block `track-power`, the bar
  // across the columns of the cockpit in columns (CockpitColumns.svelte).
  import { trackState } from '../../lib/views/cockpit';
  import type { ViewProps } from '../../lib/views/props';

  let { snapshot, t }: Pick<ViewProps, 'snapshot' | 't'> = $props();

  const track = $derived(trackState(snapshot));
</script>

<footer>
  <span class="dot" class:on={track.powered}></span>
  <span class="status-text">{t(track.key)}</span>
  {#if track.detail}
    <span class="muted">{t(track.detail)}</span>
  {/if}
</footer>

<style>
  footer {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 18px;
    border-radius: 12px;
    background: var(--surface);
    font-size: clamp(14px, 1.6vh, 22px);
  }

  .dot {
    flex-shrink: 0;
    width: 0.8em;
    height: 0.8em;
    border-radius: 50%;
    background: var(--fuel-empty);
  }

  .dot.on {
    background: var(--running-dot);
  }

  .status-text {
    font-weight: 700;
  }

  .muted {
    color: var(--muted);
  }
</style>
