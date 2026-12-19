<script lang="ts">
  // The big-screen view: the head, one large card per lane in lane order,
  // and the foot. Sizes follow the 1600 × 900 draft and scale with the
  // screen; the parts are in `blocks/`.
  import type { LogViewProps } from '../lib/views/props';
  import LaneCards from './blocks/LaneCards.svelte';
  import TvFooter from './blocks/TvFooter.svelte';
  import TvHeader from './blocks/TvHeader.svelte';

  let { snapshot, lanes, speed, log, trackLogo = null, t }: LogViewProps = $props();
</script>

<div class="tv">
  <TvHeader {snapshot} {trackLogo} {t} />

  <LaneCards {snapshot} {lanes} {speed} {t} />

  <TvFooter {snapshot} {log} {t} />
</div>

<style>
  .tv {
    /* One pixel of the 1600 × 900 draft. */
    --v: min(100vw / 1600, 100vh / 900);
    width: 100vw;
    height: 100vh;
    box-sizing: border-box;
    padding: calc(32 * var(--v)) calc(40 * var(--v));
    display: flex;
    flex-direction: column;
    gap: calc(24 * var(--v));
    font-family: var(--font-view);
    background: var(--page-bg);
    color: var(--fg);
  }
</style>
